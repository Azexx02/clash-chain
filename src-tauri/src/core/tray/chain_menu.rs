use super::chain_actions::{
    CHAIN_DIRECT_ID, CHAIN_EXIT_PREFIX, CHAIN_GROUP_PREFIX, CHAIN_NODE_PREFIX, describe_outbound,
};
use super::menu_def::{MenuIds, MenuTexts};
use crate::config::IVerge;
use crate::core::chain_runtime::ChainSnapshotView;
use anyhow::Result;
use chain_outbound::{ExitRuntimeState, OutboundTarget, RoutingMode};
use std::collections::HashMap;
use tauri::{
    AppHandle, Wry,
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuBuilder, MenuItem, PredefinedMenuItem, Submenu},
};

const MAX_TRAY_REGULAR_NODES: usize = 20;
const OUTBOUNDS_SUBMENU_ID: &str = "tray_chain_outbounds";

pub(super) fn build_chain_tray_menu(
    app_handle: &AppHandle,
    options: super::TrayMenuOptions,
    verge_settings: &IVerge,
    snapshot: Option<&ChainSnapshotView>,
    node_delays: &HashMap<String, u32>,
) -> Result<Menu<Wry>> {
    let run_state = crate::core::runstate::RUN_STATE.state();
    let tun_mode_available = options.tun_mode_enabled
        || (run_state.tun_capable()
            && (run_state.is_admin || matches!(run_state.mode, crate::core::manager::RunningMode::Service)));
    let version = env!("CARGO_PKG_VERSION");
    let hotkeys = super::create_hotkeys(verge_settings.hotkeys.as_deref());
    clash_verge_i18n::sync_locale(verge_settings.language.as_deref());
    let texts = MenuTexts::new();

    let routing_mode = snapshot.map_or(RoutingMode::Rule, |s| s.workspace.routing.mode);
    let open_window = &MenuItem::with_id(
        app_handle,
        MenuIds::DASHBOARD,
        &texts.dashboard,
        true,
        hotkeys.get("open_or_close_dashboard").copied(),
    )?;
    let rule_mode = &CheckMenuItem::with_id(
        app_handle,
        MenuIds::RULE_MODE,
        &texts.rule_mode,
        true,
        routing_mode == RoutingMode::Rule,
        hotkeys.get("clash_mode_rule").copied(),
    )?;
    let global_mode = &CheckMenuItem::with_id(
        app_handle,
        MenuIds::GLOBAL_MODE,
        &texts.global_mode,
        true,
        routing_mode == RoutingMode::Global,
        hotkeys.get("clash_mode_global").copied(),
    )?;

    let outbounds_menu = build_outbounds_submenu(app_handle, &texts, snapshot, node_delays)?;
    let system_proxy = &CheckMenuItem::with_id(
        app_handle,
        MenuIds::SYSTEM_PROXY,
        &texts.system_proxy,
        true,
        options.system_proxy_enabled,
        hotkeys.get("toggle_system_proxy").copied(),
    )?;
    let tun_mode = &CheckMenuItem::with_id(
        app_handle,
        MenuIds::TUN_MODE,
        &texts.tun_mode,
        tun_mode_available,
        options.tun_mode_enabled,
        hotkeys.get("toggle_tun_mode").copied(),
    )?;
    let lightweight_mode = &CheckMenuItem::with_id(
        app_handle,
        MenuIds::LIGHTWEIGHT_MODE,
        &texts.lightweight_mode,
        true,
        options.is_lightweight_mode,
        hotkeys.get("entry_lightweight_mode").copied(),
    )?;

    let open_dir = build_open_dir_submenu(app_handle, &texts)?;
    let more = build_more_submenu(app_handle, &texts, version)?;

    let quit_accelerator = hotkeys.get("quit").copied();
    #[cfg(target_os = "macos")]
    let quit_accelerator = quit_accelerator.or(Some("Cmd+Q"));
    let quit = &MenuItem::with_id(app_handle, MenuIds::EXIT, &texts.exit, true, quit_accelerator)?;
    let separator = &PredefinedMenuItem::separator(app_handle)?;

    let menu_items: [&dyn IsMenuItem<Wry>; 15] = [
        open_window,
        separator,
        rule_mode,
        global_mode,
        separator,
        &outbounds_menu,
        separator,
        system_proxy,
        tun_mode,
        separator,
        lightweight_mode,
        &open_dir,
        &more,
        separator,
        quit,
    ];
    Ok(MenuBuilder::new(app_handle).items(&menu_items).build()?)
}

fn build_open_dir_submenu(app_handle: &AppHandle, texts: &MenuTexts) -> Result<Submenu<Wry>> {
    let open_app_dir = &MenuItem::with_id(app_handle, MenuIds::CONF_DIR, &texts.conf_dir, true, None::<&str>)?;
    let open_core_dir = &MenuItem::with_id(app_handle, MenuIds::CORE_DIR, &texts.core_dir, true, None::<&str>)?;
    let open_logs_dir = &MenuItem::with_id(app_handle, MenuIds::LOGS_DIR, &texts.logs_dir, true, None::<&str>)?;
    let open_app_log = &MenuItem::with_id(app_handle, MenuIds::APP_LOG, &texts.app_log, true, None::<&str>)?;
    let open_core_log = &MenuItem::with_id(app_handle, MenuIds::CORE_LOG, &texts.core_log, true, None::<&str>)?;
    Ok(Submenu::with_id_and_items(
        app_handle,
        MenuIds::OPEN_DIR,
        &texts.open_dir,
        true,
        &[open_app_dir, open_core_dir, open_logs_dir, open_app_log, open_core_log],
    )?)
}

fn build_more_submenu(app_handle: &AppHandle, texts: &MenuTexts, version: &str) -> Result<Submenu<Wry>> {
    let copy_env = &MenuItem::with_id(app_handle, MenuIds::COPY_ENV, &texts.copy_env, true, None::<&str>)?;
    let close_all = &MenuItem::with_id(
        app_handle,
        MenuIds::CLOSE_ALL_CONNECTIONS,
        &texts.close_all_connections,
        true,
        None::<&str>,
    )?;
    let restart_clash = &MenuItem::with_id(
        app_handle,
        MenuIds::RESTART_CLASH,
        &texts.restart_clash,
        true,
        None::<&str>,
    )?;
    let restart_app = &MenuItem::with_id(app_handle, MenuIds::RESTART_APP, &texts.restart_app, true, None::<&str>)?;
    let app_version = &MenuItem::with_id(
        app_handle,
        MenuIds::VERGE_VERSION,
        format!("{} {version}", texts.verge_version),
        true,
        None::<&str>,
    )?;
    Ok(Submenu::with_id_and_items(
        app_handle,
        MenuIds::MORE,
        &texts.more,
        true,
        &[
            copy_env as &dyn IsMenuItem<Wry>,
            close_all,
            restart_clash,
            restart_app,
            app_version,
        ],
    )?)
}

fn build_outbounds_submenu(
    app_handle: &AppHandle,
    texts: &MenuTexts,
    snapshot: Option<&ChainSnapshotView>,
    node_delays: &HashMap<String, u32>,
) -> Result<Submenu<Wry>> {
    let Some(snap) = snapshot else {
        let placeholder = MenuItem::with_id(app_handle, "chain_loading", &texts.config_loading, false, None::<&str>)?;
        return Ok(Submenu::with_id_and_items(
            app_handle,
            OUTBOUNDS_SUBMENU_ID,
            &texts.default_outbound,
            false,
            &[&placeholder],
        )?);
    };

    let is_global = snap.workspace.routing.mode == RoutingMode::Global;
    let current_target = if is_global {
        &snap.workspace.routing.global_outbound
    } else {
        &snap.workspace.routing.default_outbound
    };
    let title = format!(
        "{} · {}",
        if is_global {
            &texts.global_outbound
        } else {
            &texts.default_outbound
        },
        describe_outbound(snap, current_target)
    );

    let mut items: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
    for exit in &snap.workspace.chain_exits {
        let selected = matches!(current_target, OutboundTarget::ChainExit { exit_id } if exit_id == &exit.id);
        let status = describe_exit_status(exit.paused, snap.telemetry.get(&exit.id), texts);
        let check = CheckMenuItem::with_id(
            app_handle,
            format!("{CHAIN_EXIT_PREFIX}{}", exit.id),
            format!("🔒 {}   | {}", exit.display_name, status),
            true,
            selected,
            None::<&str>,
        )?;
        items.push(Box::new(check));
    }

    for group in &snap.workspace.custom_groups {
        let selected = matches!(current_target, OutboundTarget::CustomGroup { group_id } if group_id == &group.id);
        let check = CheckMenuItem::with_id(
            app_handle,
            format!("{CHAIN_GROUP_PREFIX}{}", group.id),
            format!("⚙ {}", group.name),
            true,
            selected,
            None::<&str>,
        )?;
        items.push(Box::new(check));
    }

    items.push(Box::new(CheckMenuItem::with_id(
        app_handle,
        CHAIN_DIRECT_ID,
        &texts.direct_local,
        true,
        matches!(current_target, OutboundTarget::Direct),
        None::<&str>,
    )?));

    append_regular_node_items(app_handle, snap, current_target, node_delays, &mut items)?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(Box::as_ref).collect();
    Ok(Submenu::with_id_and_items(
        app_handle,
        OUTBOUNDS_SUBMENU_ID,
        title,
        true,
        &refs,
    )?)
}

fn append_regular_node_items(
    app_handle: &AppHandle,
    snap: &ChainSnapshotView,
    current_target: &OutboundTarget,
    node_delays: &HashMap<String, u32>,
    items: &mut Vec<Box<dyn IsMenuItem<Wry>>>,
) -> Result<()> {
    let mut nodes: Vec<_> = snap.subscriptions.iter().flat_map(|s| s.nodes.iter()).collect();
    if nodes.is_empty() {
        return Ok(());
    }
    items.push(Box::new(PredefinedMenuItem::separator(app_handle)?));
    let selected_extra = if let OutboundTarget::RegularNode { node: cur } = current_target
        && !nodes
            .iter()
            .take(MAX_TRAY_REGULAR_NODES)
            .any(|n| n.source_id == cur.source_id && n.fingerprint == cur.fingerprint)
    {
        nodes
            .iter()
            .find(|n| n.source_id == cur.source_id && n.fingerprint == cur.fingerprint)
            .copied()
    } else {
        None
    };
    nodes.truncate(MAX_TRAY_REGULAR_NODES);
    if let Some(extra) = selected_extra {
        nodes.push(extra);
    }

    for node in nodes {
        let selected = matches!(
            current_target,
            OutboundTarget::RegularNode { node: cur }
                if cur.source_id == node.source_id && cur.fingerprint == node.fingerprint
        );
        let key = format!("{}:{}", node.source_id, node.fingerprint);
        let delay_str = node_delays
            .get(&key)
            .map_or_else(|| "-ms".to_owned(), |d| format!("{d}ms"));
        items.push(Box::new(CheckMenuItem::with_id(
            app_handle,
            format!("{CHAIN_NODE_PREFIX}{}|{}", node.source_id, node.fingerprint),
            format!("{}   | {}", node.display_name, delay_str),
            true,
            selected,
            None::<&str>,
        )?));
    }
    Ok(())
}

fn describe_exit_status(paused: bool, tel: Option<&chain_outbound::ExitTelemetry>, texts: &MenuTexts) -> String {
    if paused {
        return texts.status_paused.to_string();
    }
    let Some(tel) = tel else {
        return texts.status_ready.to_string();
    };
    if matches!(tel.state, ExitRuntimeState::Frozen { .. }) {
        return texts.status_frozen.to_string();
    }
    if let Some(rtt) = tel.last_rtt_ms {
        return format!("{rtt}ms");
    }
    if let Some(ip) = &tel.observed_exit_ip {
        return ip.clone();
    }
    texts.status_ready.to_string()
}
