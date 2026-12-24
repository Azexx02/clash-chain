use super::{CmdResult, StringifyErr as _, coded_error, dashboard::resolve_live_proxy};
use crate::core::{CoreManager, SilentUpdater, manager::RunningMode};
use serde::Deserialize;
use std::time::Duration;
use tauri::AppHandle;

const GITHUB_LATEST_RELEASE_URL: &str = "https://api.github.com/repos/Azexx02/clash-chain/releases/latest";
const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/Azexx02/clash-chain/releases";

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub notes: Option<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub can_in_app_install: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let without_build = trimmed.split('+').next()?;
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p.to_owned())),
        Some((c, _)) => (c, None),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre))
}

pub(super) fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some((cm, cn, cp, cpre)), Some((lm, ln, lp, lpre))) = (parse_semver(current), parse_semver(latest)) else {
        return false;
    };
    match (lm, ln, lp).cmp(&(cm, cn, cp)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (cpre, lpre) {
            (Some(_), None) => true,
            (Some(a), Some(b)) => a < b,
            _ => false,
        },
    }
}

async fn fetch_github_latest(current_version: &str) -> Result<GitHubRelease, String> {
    let ua = format!("clash-chain/{current_version}");
    let mut attempts = Vec::new();
    if !matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning)
        && let Ok(proxy) = resolve_live_proxy().await
    {
        attempts.push(Some(proxy));
    }
    attempts.push(None);

    let mut last_err = String::from("no HTTP attempt succeeded");
    for proxy in attempts {
        let mut builder = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(8))
            .user_agent(&ua);
        if let Some(p) = proxy {
            builder = builder.proxy(p);
        }
        let client = builder.build().map_err(|e| e.to_string())?;
        let resp = match client.get(GITHUB_LATEST_RELEASE_URL).send().await {
            Ok(r) => r,
            Err(err) => {
                last_err = err.to_string();
                continue;
            }
        };
        if !resp.status().is_success() {
            last_err = format!("GitHub Releases API HTTP {}", resp.status());
            continue;
        }
        return resp
            .json::<GitHubRelease>()
            .await
            .map_err(|e| format!("invalid GitHub release JSON: {e}"));
    }
    Err(last_err)
}

#[tauri::command]
#[specta::specta]
pub fn get_app_version(app_handle: AppHandle) -> String {
    app_handle.package_info().version.to_string()
}

#[tauri::command]
#[specta::specta]
pub async fn check_app_update(app_handle: AppHandle) -> CmdResult<AppUpdateInfo> {
    let current_version = app_handle.package_info().version.to_string();
    let updater_err = match SilentUpdater::check(&app_handle).await {
        Ok(Some(update)) => {
            let latest_version = update.version.clone();
            let release_url = format!("{ALLOWED_RELEASE_PREFIX}/tag/v{latest_version}");
            return Ok(AppUpdateInfo {
                current_version,
                latest_version,
                has_update: true,
                notes: update.body,
                published_at: update.date.map(|d| d.to_string()),
                release_url,
                can_in_app_install: true,
            });
        }
        Ok(None) => {
            return Ok(AppUpdateInfo {
                latest_version: current_version.clone(),
                current_version,
                has_update: false,
                notes: None,
                published_at: None,
                release_url: format!("{ALLOWED_RELEASE_PREFIX}/latest"),
                can_in_app_install: true,
            });
        }
        Err(err) => err.to_string(),
    };

    match fetch_github_latest(&current_version).await {
        Ok(rel) => {
            let latest_version = rel.tag_name.trim_start_matches('v').to_owned();
            let has_update = is_newer_version(&current_version, &rel.tag_name);
            let release_url = if rel.html_url.starts_with(ALLOWED_RELEASE_PREFIX) {
                rel.html_url
            } else {
                format!("{ALLOWED_RELEASE_PREFIX}/latest")
            };
            Ok(AppUpdateInfo {
                current_version,
                latest_version,
                has_update,
                notes: rel.body,
                published_at: rel.published_at,
                release_url,
                can_in_app_install: false,
            })
        }
        Err(gh_err) => Err(coded_error(
            "UPDATE_CHECK_FAILED",
            format!("updater: {updater_err}; fallback: {gh_err}"),
        )),
    }
}

#[tauri::command]
#[specta::specta]
pub fn open_release_url(url: String) -> CmdResult<()> {
    if !url.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err(coded_error("INVALID_RELEASE_URL", "Disallowed release URL"));
    }
    open::that(&url).stringify_err()
}

#[cfg(test)]
mod tests {
    use super::is_newer_version;

    #[test]
    fn compares_semver_versions_accurately() {
        assert!(is_newer_version("1.1.1", "1.1.2"));
        assert!(is_newer_version("1.1.1", "v1.2.0"));
        assert!(is_newer_version("1.1.9", "1.2.0"));
        assert!(!is_newer_version("1.1.1", "1.1.1"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
        assert!(is_newer_version("v1.2.0-beta.1", "1.2.0"));
        assert!(!is_newer_version("1.1.1+5", "1.1.1"));
    }
}
