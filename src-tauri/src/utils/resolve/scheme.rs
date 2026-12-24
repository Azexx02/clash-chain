use crate::core::notify::{
    NoticeStatus, Refresh, announce,
    notification::{DeepLinkImportPayload, DeepLinkImportStatus},
};
use anyhow::Result;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::Url;
use tristr::alias::String;

use crate::{
    config::{Config, PrfItem, build_remote_profile, profiles},
    core::{chain_runtime::ChainRuntimeService, handle, lightweight, timer::Timer},
    utils::{help, window_manager::WindowManager},
};
use clash_verge_logging::{Type, logging, logging_error};
use clash_verge_subscription::decode_subscription_link;

const DUPLICATE_SUPPRESSION_WINDOW: Duration = Duration::from_secs(2);

static DEEP_LINK_SEQ: AtomicU64 = AtomicU64::new(1);
static PENDING_DEEP_LINK_IMPORT: Mutex<Option<DeepLinkImportPayload>> = Mutex::new(None);
static LAST_DEEP_LINK: Mutex<Option<(std::string::String, Instant)>> = Mutex::new(None);

pub(crate) fn is_deep_link_arg(arg: &str) -> bool {
    let trimmed = arg.trim().to_ascii_lowercase();
    trimmed.starts_with("clash:") || trimmed.starts_with("clash-verge:")
}

pub(crate) fn take_pending_deep_link_import() -> Option<DeepLinkImportPayload> {
    PENDING_DEEP_LINK_IMPORT.lock().take()
}

fn next_deep_link_id() -> u64 {
    DEEP_LINK_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn should_suppress_duplicate(raw: &str, now: Instant) -> bool {
    let mut guard = LAST_DEEP_LINK.lock();
    if let Some((prev, seen_at)) = guard.as_ref()
        && prev == raw
        && now.saturating_duration_since(*seen_at) < DUPLICATE_SUPPRESSION_WINDOW
    {
        return true;
    }
    *guard = Some((raw.to_owned(), now));
    false
}

fn record_and_emit_deep_link(
    id: u64,
    status: DeepLinkImportStatus,
    uid: Option<std::string::String>,
    name: Option<std::string::String>,
    error: Option<std::string::String>,
) {
    let payload = DeepLinkImportPayload {
        id,
        status,
        uid,
        name,
        error,
    };
    *PENDING_DEEP_LINK_IMPORT.lock() = Some(payload.clone());
    if crate::APP_HANDLE.get().is_some() {
        handle::Handle::notify_deep_link_import(payload);
    }
}

async fn show_window_for_deep_link() {
    if crate::APP_HANDLE.get().is_some() && !lightweight::exit_lightweight_mode().await {
        WindowManager::show_main_window().await;
    }
}

pub(super) async fn resolve_scheme(param: &str) -> Result<()> {
    let param_str = if param.starts_with('[') && param.len() > 4 {
        param
            .get(2..param.len() - 2)
            .ok_or_else(|| anyhow::anyhow!("Invalid string slice boundaries"))?
    } else {
        param
    };
    let trimmed = param_str.trim();
    let masked_deep_link = help::mask_url(trimmed);

    logging!(debug, Type::Config, "received deep link: {masked_deep_link}");

    if should_suppress_duplicate(trimmed, Instant::now()) {
        logging!(
            debug,
            Type::Config,
            "suppressing duplicate deep link: {masked_deep_link}"
        );
        show_window_for_deep_link().await;
        return Ok(());
    }

    let import_id = next_deep_link_id();
    show_window_for_deep_link().await;

    let link_parsed = match Url::parse(trimmed) {
        Ok(url) => url,
        Err(e) => {
            let msg = format!("无法解析导入链接：{e}");
            record_and_emit_deep_link(import_id, DeepLinkImportStatus::Failed, None, None, Some(msg));
            return Err(anyhow::anyhow!(
                "failed to parse deep link: {e:?}, param: {masked_deep_link}"
            ));
        }
    };

    let Some(link) = decode_subscription_link(&link_parsed) else {
        logging!(
            warn,
            Type::Config,
            "missing url parameter in deep link: {masked_deep_link}"
        );
        record_and_emit_deep_link(
            import_id,
            DeepLinkImportStatus::Failed,
            None,
            None,
            Some("导入链接缺少订阅地址参数 (url)".to_owned()),
        );
        return Ok(());
    };

    let name = link.name.map(String::from);
    let display_name = name.as_deref().map(str::to_owned);
    record_and_emit_deep_link(import_id, DeepLinkImportStatus::Importing, None, display_name, None);
    import_subscription(import_id, &link.url, name.as_ref()).await;
    Ok(())
}

async fn import_subscription(import_id: u64, url: &str, name: Option<&String>) {
    let display_name = name.map(|n| n.to_string());

    let Some(mut item) = fetch_profile_item(import_id, url, name).await else {
        return;
    };

    let uid = item.uid.clone().unwrap_or_default();
    let item_name = item.name.as_deref().map(str::to_owned).or(display_name);

    if let Err(e) = profiles::append_profile(&mut item).await {
        logging!(error, Type::Config, "failed to import subscription url: {:?}", e);
        Config::profiles().await.discard();
        let msg = e.to_string();
        handle::Handle::notice(NoticeStatus::ImportSubUrlError, msg.clone());
        record_and_emit_deep_link(import_id, DeepLinkImportStatus::Failed, None, item_name, Some(msg));
        return;
    }

    if let Err(e) = profiles::save_committed_profiles().await {
        logging!(error, Type::Config, "failed to save imported subscription: {e:#}");
        let msg = e.to_string();
        handle::Handle::notice(NoticeStatus::ImportSubUrlError, msg.clone());
        record_and_emit_deep_link(import_id, DeepLinkImportStatus::Failed, None, item_name, Some(msg));
        return;
    }

    logging_error!(Type::Timer, Timer::global().refresh().await);
    if !uid.is_empty() {
        handle::Handle::notify_profile_changed(&uid);
    }
    announce(Refresh::Profiles);

    if let Err(err) = ChainRuntimeService::global().sync_after_profiles_change().await {
        logging!(warn, Type::Config, "同步链式运行时配置失败: {err:#}");
    }

    handle::Handle::notice(NoticeStatus::ImportSubUrlOk, "");
    record_and_emit_deep_link(
        import_id,
        DeepLinkImportStatus::Succeeded,
        (!uid.is_empty()).then(|| uid.to_string()),
        item_name,
        None,
    );
}

async fn fetch_profile_item(import_id: u64, url: &str, name: Option<&String>) -> Option<PrfItem> {
    match build_remote_profile(url, name, None, None).await {
        Ok(item) => Some(item),
        Err(e) => {
            logging!(error, Type::Config, "failed to parse profile from url: {:?}", e);
            let msg = e.to_string();
            handle::Handle::notice(NoticeStatus::ImportSubUrlError, msg.clone());
            record_and_emit_deep_link(
                import_id,
                DeepLinkImportStatus::Failed,
                None,
                name.map(|n| n.to_string()),
                Some(msg),
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_clash_and_clash_verge_deep_links_case_insensitively() {
        assert!(is_deep_link_arg(
            "clash://install-config?url=https%3A%2F%2Fcdn.ththsub.com%2Fx%2F0cah6tyazawg-db128be9%3Fclash%3D1%26neo%3D0"
        ));
        assert!(is_deep_link_arg(
            "CLASH://install-config?url=https://example.invalid/sub"
        ));
        assert!(is_deep_link_arg(
            "  clash-verge://install-config?url=https://example.invalid/sub  "
        ));
        assert!(!is_deep_link_arg("https://example.invalid/sub"));
        assert!(!is_deep_link_arg("--silent"));
    }

    #[test]
    fn records_monotonic_pending_deep_link_events_and_clears_on_take() {
        let _ = take_pending_deep_link_import();
        let first_id = next_deep_link_id();
        let second_id = next_deep_link_id();
        assert!(second_id > first_id);

        record_and_emit_deep_link(
            first_id,
            DeepLinkImportStatus::Importing,
            None,
            Some("Sub A".to_owned()),
            None,
        );
        let taken = take_pending_deep_link_import();
        assert_eq!(
            taken,
            Some(DeepLinkImportPayload {
                id: first_id,
                status: DeepLinkImportStatus::Importing,
                uid: None,
                name: Some("Sub A".to_owned()),
                error: None,
            })
        );
        assert!(take_pending_deep_link_import().is_none());
    }

    #[test]
    fn suppresses_duplicate_deep_link_within_window() {
        let start = Instant::now();
        let link = "clash://install-config?url=https%3A%2F%2Fexample.invalid%2Fdup-test";
        *LAST_DEEP_LINK.lock() = None;
        assert!(!should_suppress_duplicate(link, start));
        assert!(should_suppress_duplicate(link, start + Duration::from_millis(500)));
        assert!(!should_suppress_duplicate(link, start + DUPLICATE_SUPPRESSION_WINDOW));
    }
}
