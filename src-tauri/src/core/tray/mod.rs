use crate::config::{Config, IVerge};
use crate::core::chain_runtime::ChainRuntimeService;
use crate::core::lightweight;
use crate::core::lightweight::is_in_lightweight_mode;
use crate::core::tray::menu_def::TrayAction;
use crate::process::AsyncHandler;
use crate::singleton;
use crate::utils::window_manager::WindowManager;
use crate::{
    Type, cmd, feat, logging,
    utils::{dirs::find_target_icons, help},
};
use clash_verge_limiter::{Limiter, SystemClock, SystemLimiter};
use clash_verge_logging::logging_error;
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tokio::fs;

use super::handle;
use anyhow::Result;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;
use tauri::{AppHandle, image::Image, menu::MenuEvent};

/// macOS scales tray images down to 22pt; pad the height so the artwork itself is drawn at 20pt.
#[cfg(target_os = "macos")]
fn tray_image(bytes: &[u8]) -> tauri::Result<Image<'static>> {
    const IMAGE_POINTS: u32 = 22;
    const ARTWORK_POINTS: u32 = 20;

    let image = Image::from_bytes(bytes)?;
    let height = (image.height() * IMAGE_POINTS).div_ceil(ARTWORK_POINTS);
    let row = image.width() as usize * 4;
    let top = (height - image.height()) as usize / 2;
    let mut rgba = vec![0; row * top];
    rgba.extend_from_slice(image.rgba());
    rgba.resize(row * height as usize, 0);
    Ok(Image::new_owned(rgba, image.width(), height))
}

#[cfg(not(target_os = "macos"))]
fn tray_image(bytes: &[u8]) -> tauri::Result<Image<'static>> {
    Image::from_bytes(bytes)
}

mod chain_actions;
mod chain_menu;
mod menu_def;
#[cfg(target_os = "macos")]
mod speed_task;
use menu_def::MenuIds;

const TRAY_CLICK_DEBOUNCE_MS: u64 = 300;
pub const TRAY_ID: &str = "clash-chain-tray";

static TOOLTIP_VERSION: LazyLock<&'static str> = LazyLock::new(|| {
    let v = env!("CARGO_PKG_VERSION");
    v.split_once('+').map_or_else(
        || v,
        |(main, rest)| Box::leak(format!("{main}+{}", rest.split('.').next().unwrap_or("")).into_boxed_str()),
    )
});

#[derive(Clone, Copy)]
pub(super) struct TrayMenuOptions {
    pub(super) system_proxy_enabled: bool,
    pub(super) tun_mode_enabled: bool,
    pub(super) is_lightweight_mode: bool,
}

#[derive(Clone)]
struct TrayState {}

enum IconKind {
    Common,
    SysProxy,
    Tun,
}

pub struct Tray {
    limiter: SystemLimiter,
    #[cfg(target_os = "macos")]
    speed_controller: speed_task::TraySpeedController,
}

impl TrayState {
    async fn get_tray_icon(verge: &IVerge) -> (bool, Cow<'_, [u8]>) {
        let tun_mode = verge.enable_tun_mode.unwrap_or(false) && crate::core::runstate::RUN_STATE.state().tun_capable();
        let system_mode = verge.enable_system_proxy.unwrap_or(false);
        let kind = if tun_mode {
            IconKind::Tun
        } else if system_mode {
            IconKind::SysProxy
        } else {
            IconKind::Common
        };
        Self::load_icon(verge, kind).await
    }

    async fn load_icon(verge: &IVerge, kind: IconKind) -> (bool, Cow<'_, [u8]>) {
        let (custom_enabled, icon_name) = match kind {
            IconKind::Common => (verge.common_tray_icon.unwrap_or(false), "common"),
            IconKind::SysProxy => (verge.sysproxy_tray_icon.unwrap_or(false), "sysproxy"),
            IconKind::Tun => (verge.tun_tray_icon.unwrap_or(false), "tun"),
        };

        if custom_enabled
            && let Ok(Some(path)) = find_target_icons(icon_name)
            && let Ok(data) = fs::read(path).await
        {
            return (true, Cow::Owned(data));
        }

        Self::default_icon(verge, kind)
    }

    #[allow(clippy::missing_const_for_fn)]
    fn default_icon(verge: &IVerge, kind: IconKind) -> (bool, Cow<'_, [u8]>) {
        #[cfg(target_os = "macos")]
        {
            let is_mono = verge.tray_icon.as_deref().unwrap_or("monochrome") == "monochrome";
            if is_mono {
                return (
                    false,
                    match kind {
                        IconKind::Common => Cow::Borrowed(include_bytes!("../../../icons/tray-icon-mono.ico")),
                        IconKind::SysProxy => {
                            Cow::Borrowed(include_bytes!("../../../icons/tray-icon-sys-mono-new.ico"))
                        }
                        IconKind::Tun => Cow::Borrowed(include_bytes!("../../../icons/tray-icon-tun-mono-new.ico")),
                    },
                );
            }
        }

        #[cfg(not(target_os = "macos"))]
        let _ = verge;

        (
            false,
            match kind {
                IconKind::Common => Cow::Borrowed(include_bytes!("../../../icons/tray-icon.ico")),
                IconKind::SysProxy => Cow::Borrowed(include_bytes!("../../../icons/tray-icon-sys.ico")),
                IconKind::Tun => Cow::Borrowed(include_bytes!("../../../icons/tray-icon-tun.ico")),
            },
        )
    }
}

impl Default for Tray {
    #[allow(clippy::unwrap_used)]
    fn default() -> Self {
        Self {
            limiter: Limiter::new(Duration::from_millis(TRAY_CLICK_DEBOUNCE_MS), SystemClock),
            #[cfg(target_os = "macos")]
            speed_controller: speed_task::TraySpeedController::new(),
        }
    }
}

singleton!(Tray, TRAY);

impl Tray {
    fn new() -> Self {
        Self::default()
    }

    pub async fn init(&self) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘初始化");
            return Ok(());
        }

        let app_handle = handle::Handle::app_handle();

        match self.create_tray_from_handle(app_handle).await {
            Ok(_) => {
                logging!(info, Type::Tray, "System tray created successfully");
            }
            Err(e) => {
                logging!(
                    warn,
                    Type::Tray,
                    "System tray creation failed: {e}, Application will continue running without tray icon",
                );
            }
        }
        Ok(())
    }

    pub async fn update_click_behavior(&self) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘点击行为更新");
            return Ok(());
        }

        let app_handle = handle::Handle::app_handle();
        let tray_event = { Config::verge().await.latest_arc().tray_event.clone() };
        let tray_event = TrayAction::from(tray_event.as_deref().unwrap_or("main_window"));
        let tray = app_handle
            .tray_by_id(TRAY_ID)
            .ok_or_else(|| anyhow::anyhow!("Failed to get main tray"))?;
        match tray_event {
            TrayAction::TrayMenu => tray.set_show_menu_on_left_click(true)?,
            _ => tray.set_show_menu_on_left_click(false)?,
        }
        Ok(())
    }

    pub async fn update_menu(&self) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘菜单更新");
            return Ok(());
        }
        let app_handle = handle::Handle::app_handle();
        self.update_menu_internal(app_handle, true).await
    }

    async fn update_menu_internal(&self, app_handle: &AppHandle, include_delays: bool) -> Result<()> {
        let Some(tray) = app_handle.tray_by_id(TRAY_ID) else {
            logging!(warn, Type::Tray, "Failed to update tray menu: tray not found");
            return Ok(());
        };

        let verge = Config::verge().await;

        let service = ChainRuntimeService::global();
        let snapshot = service.snapshot().await.ok();
        let node_delays = if include_delays {
            tokio::time::timeout(Duration::from_millis(800), service.get_node_delays())
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default()
        } else {
            HashMap::new()
        };

        let (tx, rx) = tokio::sync::oneshot::channel();
        let dispatch_handle = app_handle.clone();
        app_handle
            .run_on_main_thread(move || {
                let _ = tx.send((|| -> Result<()> {
                    let verge = verge.latest_arc();
                    let menu = chain_menu::build_chain_tray_menu(
                        &dispatch_handle,
                        TrayMenuOptions {
                            system_proxy_enabled: verge.enable_system_proxy.unwrap_or(false),
                            tun_mode_enabled: verge.enable_tun_mode.unwrap_or(false),
                            is_lightweight_mode: is_in_lightweight_mode(),
                        },
                        &verge,
                        snapshot.as_ref(),
                        &node_delays,
                    )?;
                    logging_error!(Type::Tray, tray.set_menu(Some(menu)));
                    Ok(())
                })());
            })
            .map_err(|e| anyhow::anyhow!("Failed to dispatch tray menu update: {e}"))?;
        rx.await
            .map_err(|_| anyhow::anyhow!("Tray menu update returned no result"))??;

        logging!(debug, Type::Tray, "托盘菜单更新成功");
        Ok(())
    }

    pub async fn update_icon(&self, verge: &IVerge) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘图标更新");
            return Ok(());
        }

        let app_handle = handle::Handle::app_handle();

        let Some(tray) = app_handle.tray_by_id(TRAY_ID) else {
            logging!(warn, Type::Tray, "Failed to update tray icon: tray not found");
            return Ok(());
        };

        let (_is_custom_icon, icon_bytes) = TrayState::get_tray_icon(verge).await;

        let icon = Some(tray_image(&icon_bytes)?);
        #[cfg(target_os = "macos")]
        let result = if verge.tray_icon.as_ref().is_none_or(|v| v == "monochrome") {
            tray.set_icon_templated(icon)
        } else {
            tray.set_icon(icon)
        };
        #[cfg(not(target_os = "macos"))]
        let result = tray.set_icon(icon);
        logging_error!(Type::Tray, result);

        Ok(())
    }

    pub async fn update_tooltip(&self) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘提示更新");
            return Ok(());
        }

        let app_handle = handle::Handle::app_handle();
        let verge = Config::verge().await.latest_arc();
        let system_proxy = verge.enable_system_proxy.unwrap_or(false);
        let tun_mode = verge.enable_tun_mode.unwrap_or(false) && crate::core::runstate::RUN_STATE.state().tun_capable();
        let snapshot = ChainRuntimeService::global().snapshot().await.ok();
        let tooltip = chain_actions::build_chain_tooltip(*TOOLTIP_VERSION, snapshot.as_ref(), system_proxy, tun_mode);

        let Some(tray) = app_handle.tray_by_id(TRAY_ID) else {
            logging!(warn, Type::Tray, "Failed to update tray tooltip: tray not found");
            return Ok(());
        };

        logging_error!(Type::Tray, tray.set_tooltip(Some(&tooltip)));
        Ok(())
    }

    pub async fn update_part(&self) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘局部更新");
            return Ok(());
        }
        let verge = Config::verge().await.data_arc();
        let app_handle = handle::Handle::app_handle();
        self.update_menu_internal(app_handle, false).await?;
        self.update_icon(&verge).await?;
        #[cfg(target_os = "macos")]
        self.update_speed_task(verge.enable_tray_speed.unwrap_or(false));
        self.update_tooltip().await?;
        Ok(())
    }

    pub async fn update_menu_and_icon(&self) {
        logging_error!(Type::Tray, self.update_menu().await);
        let verge = Config::verge().await.data_arc();
        logging_error!(Type::Tray, self.update_icon(&verge).await);
    }

    async fn create_tray_from_handle(&self, app_handle: &AppHandle) -> Result<()> {
        if handle::Handle::global().is_exiting() {
            logging!(debug, Type::Tray, "应用正在退出，跳过托盘创建");
            return Ok(());
        }

        logging!(info, Type::Tray, "正在从AppHandle创建系统托盘");

        let verge = Config::verge().await.data_arc();

        let icon_bytes = TrayState::get_tray_icon(&verge).await.1;
        let icon = tray_image(&icon_bytes)?;

        let builder = TrayIconBuilder::with_id(TRAY_ID);
        #[cfg(target_os = "macos")]
        let builder = if verge.tray_icon.as_ref().is_none_or(|v| v == "monochrome") {
            builder.icon_templated(icon)
        } else {
            builder.icon(icon)
        };
        #[cfg(not(target_os = "macos"))]
        let builder = builder.icon(icon);

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let show_menu_on_left_click = verge.tray_event.as_ref().is_some_and(|v| v == "tray_menu");

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let builder = builder.show_menu_on_left_click(show_menu_on_left_click);

        let tray = builder.build(app_handle)?;
        tray.on_tray_icon_event(on_tray_icon_event);
        tray.on_menu_event(on_menu_event);
        Ok(())
    }

    fn should_handle_tray_click(&self) -> bool {
        let allow = self.limiter.check();
        if !allow {
            logging!(debug, Type::Tray, "tray click rate limited");
        }
        allow
    }

    #[cfg(target_os = "macos")]
    pub fn update_speed_task(&self, enable_tray_speed: bool) {
        self.speed_controller.update_task(enable_tray_speed);
    }
}

pub(super) fn create_hotkeys(hotkeys: Option<&[tristr::alias::String]>) -> HashMap<&str, &str> {
    hotkeys.map_or_default(|h| {
        h.iter()
            .filter_map(|item| {
                let mut parts = item.split(',');
                match (parts.next(), parts.next()) {
                    (Some(func), Some(key)) => {
                        // 托盘菜单的 `accelerator` 在 Linux/Windows 下不支持小键盘按键，Windows 下也不支持 Win 键（前端上报为 `CMD`）
                        let uppercase_key = key.to_uppercase();
                        let unsupported =
                            uppercase_key.contains("NUMPAD") || (cfg!(windows) && uppercase_key.contains("CMD"));
                        if unsupported { None } else { Some((func, key)) }
                    }
                    _ => None,
                }
            })
            .collect::<HashMap<&str, &str>>()
    })
}

fn on_tray_icon_event(_tray_icon: &TrayIcon, tray_event: TrayIconEvent) {
    if matches!(
        tray_event,
        TrayIconEvent::Move { .. } | TrayIconEvent::Leave { .. } | TrayIconEvent::Enter { .. }
    ) {
        return;
    }

    const CLICK_STATE: MouseButtonState = if cfg!(target_os = "linux") {
        MouseButtonState::Up
    } else {
        MouseButtonState::Down
    };
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: CLICK_STATE,
        ..
    } = tray_event
    {
        #[allow(clippy::use_self)]
        if !Tray::global().should_handle_tray_click() {
            return;
        }

        AsyncHandler::spawn(|| async move {
            let configured_event = if cfg!(target_os = "linux") {
                None
            } else {
                Config::verge().await.data_arc().tray_event.clone()
            };
            let verge_tray_event = configured_event.as_deref().unwrap_or("main_window");
            let verge_tray_action = TrayAction::from(verge_tray_event);
            logging!(debug, Type::Tray, "tray event: {verge_tray_action:?}");
            match verge_tray_action {
                TrayAction::SystemProxy => {
                    let _ = feat::toggle_system_proxy().await;
                }
                TrayAction::TunMode => {
                    let _ = feat::toggle_tun_mode(None).await;
                }
                TrayAction::MainWindow => {
                    if !lightweight::exit_lightweight_mode().await {
                        WindowManager::show_main_window().await;
                    };
                }
                // tray_menu 模式下菜单由系统原生展示（见 set_show_menu_on_left_click），
                // 左键点击事件无需额外处理
                TrayAction::TrayMenu => {}
                TrayAction::Unknown => {
                    logging!(warn, Type::Tray, "invalid tray event: {}", verge_tray_event);
                }
            };
        });
    }
}

fn on_menu_event(_: &AppHandle, event: MenuEvent) {
    if !Tray::global().should_handle_tray_click() {
        return;
    }
    if event.id.as_ref().is_empty() {
        return;
    }
    AsyncHandler::spawn(move || async move {
        if chain_actions::handle_chain_menu_event(event.id.as_ref()).await {
            return;
        }
        match event.id.as_ref() {
            MenuIds::DASHBOARD => {
                logging!(info, Type::Tray, "托盘菜单点击: 打开窗口");
                if !lightweight::exit_lightweight_mode().await {
                    WindowManager::show_main_window().await;
                };
            }
            MenuIds::SYSTEM_PROXY => {
                let _ = feat::toggle_system_proxy().await;
            }
            MenuIds::TUN_MODE => {
                feat::toggle_tun_mode(None).await;
            }
            MenuIds::CLOSE_ALL_CONNECTIONS => {
                if let Err(err) = handle::Handle::mihomo().close_all_connections().await {
                    logging!(error, Type::Tray, "Failed to close all connections from tray: {err}");
                }
            }
            MenuIds::COPY_ENV => {
                if let Err(err) = feat::copy_clash_env().await {
                    logging!(
                        error,
                        Type::Tray,
                        "Failed to copy proxy environment variables from tray: {err:#}"
                    );
                }
            }
            MenuIds::CONF_DIR => {
                let _ = cmd::open_app_dir().await;
            }
            MenuIds::CORE_DIR => {
                let _ = cmd::open_core_dir().await;
            }
            MenuIds::LOGS_DIR => {
                let _ = cmd::open_logs_dir().await;
            }
            MenuIds::APP_LOG => {
                let _ = help::open_app_latest_log();
            }
            MenuIds::CORE_LOG => {
                let _ = help::open_core_latest_log().await;
            }
            MenuIds::RESTART_CLASH => feat::restart_clash_core().await,
            MenuIds::RESTART_APP => feat::restart_app().await,
            MenuIds::LIGHTWEIGHT_MODE => {
                if !is_in_lightweight_mode() {
                    lightweight::entry_lightweight_mode().await;
                } else {
                    lightweight::exit_lightweight_mode().await;
                }
            }
            MenuIds::EXIT => {
                feat::quit().await;
            }
            _ => {
                logging!(debug, Type::Tray, "Unhandled tray menu event: {:?}", event.id);
            }
        }
    });
}
