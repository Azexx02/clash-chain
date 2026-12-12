use super::CmdResult;
use super::audit_process::{OsSocketProcessIndex, resolve_connection_process};
use crate::core::handle::Handle;
use std::collections::HashMap;
use tauri_plugin_dialog::DialogExt as _;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunningProcessItem {
    pub name: String,
    pub path: String,
    pub has_active_connection: bool,
}

const EXCLUDED_SELF_PROCESSES: &[&str] = &[
    "clash-chain.exe",
    "clash-chain",
    "verge-mihomo.exe",
    "verge-mihomo-alpha.exe",
    "verge-mihomo",
    "clash-verge-service.exe",
    "clash-verge-service",
];

const NOISY_OS_PROCESSES: &[&str] = &[
    "system",
    "registry",
    "idle",
    "memory compression",
    "secure system",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "conhost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "ctfmon.exe",
    "runtimebroker.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "dllhost.exe",
    "taskhostw.exe",
    "wmiprvse.exe",
    "spoolsv.exe",
    "searchindexer.exe",
    "audiodg.exe",
    "msmpeng.exe",
    "nissrv.exe",
    "securityhealthservice.exe",
    "aggregatorhost.exe",
    "mousocoreworker.exe",
    "tiworker.exe",
    "trustedinstaller.exe",
];

fn is_self_process(lower_name: &str) -> bool {
    EXCLUDED_SELF_PROCESSES.contains(&lower_name)
}

fn is_noisy_os_process(lower_name: &str) -> bool {
    NOISY_OS_PROCESSES.contains(&lower_name)
}

#[cfg(windows)]
fn enumerate_os_processes() -> Vec<(String, String)> {
    use super::audit_process::{query_process_image_path, snapshot_process_names};

    let pid_names = snapshot_process_names();
    let mut grouped: HashMap<String, (String, Vec<u32>)> = HashMap::new();
    for (pid, name) in pid_names {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        let entry = grouped.entry(key).or_insert_with(|| (trimmed.to_owned(), Vec::new()));
        entry.1.push(pid);
    }

    let mut out = Vec::with_capacity(grouped.len());
    for (_, (name, pids)) in grouped {
        let mut path = String::new();
        for pid in pids.into_iter().take(2) {
            let candidate = query_process_image_path(pid);
            if !candidate.is_empty() {
                path = candidate;
                break;
            }
        }
        out.push((name, path));
    }
    out
}

#[cfg(target_os = "linux")]
fn enumerate_os_processes() -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let fname_str = fname.to_string_lossy();
        if !fname_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(comm) = std::fs::read_to_string(proc_dir.join("comm")) else {
            continue;
        };
        let name = comm.trim().to_owned();
        if name.is_empty() {
            continue;
        }
        let path = std::fs::read_link(proc_dir.join("exe"))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push((name, path));
    }
    out
}

#[cfg(not(any(windows, target_os = "linux")))]
fn enumerate_os_processes() -> Vec<(String, String)> {
    Vec::new()
}

fn merge_and_sort_processes(
    os_processes: Vec<(String, String)>,
    active_processes: Vec<(String, String)>,
) -> Vec<RunningProcessItem> {
    let mut by_key: HashMap<String, RunningProcessItem> = HashMap::new();

    for (name, path) in active_processes {
        let trimmed = name.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty() || is_self_process(&lower) {
            continue;
        }
        let entry = by_key.entry(lower).or_insert_with(|| RunningProcessItem {
            name: trimmed.to_owned(),
            path: path.trim().to_owned(),
            has_active_connection: true,
        });
        entry.has_active_connection = true;
        if entry.path.is_empty() && !path.trim().is_empty() {
            entry.path = path.trim().to_owned();
        }
    }

    for (name, path) in os_processes {
        let trimmed = name.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty() || is_self_process(&lower) {
            continue;
        }
        if let Some(existing) = by_key.get_mut(&lower) {
            if existing.path.is_empty() && !path.trim().is_empty() {
                existing.path = path.trim().to_owned();
            }
            continue;
        }
        if is_noisy_os_process(&lower) {
            continue;
        }
        by_key.insert(
            lower,
            RunningProcessItem {
                name: trimmed.to_owned(),
                path: path.trim().to_owned(),
                has_active_connection: false,
            },
        );
    }

    let mut list: Vec<RunningProcessItem> = by_key.into_values().collect();
    list.sort_by(|a, b| {
        b.has_active_connection
            .cmp(&a.has_active_connection)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    list
}

#[tauri::command]
#[specta::specta]
pub async fn list_running_processes() -> CmdResult<Vec<RunningProcessItem>> {
    let mut active_processes = Vec::new();
    if let Ok(conns) = Handle::mihomo().get_connections().await {
        let mut sock_idx: Option<OsSocketProcessIndex> = None;
        for conn in conns.connections.unwrap_or_default() {
            let resolved = resolve_connection_process(&conn, &mut sock_idx);
            if matches!(resolved.source, "mihomo" | "os_socket") && !resolved.name.is_empty() {
                active_processes.push((resolved.name, resolved.path));
            }
        }
    }

    let os_processes = tokio::task::spawn_blocking(enumerate_os_processes)
        .await
        .unwrap_or_default();

    Ok(merge_and_sort_processes(os_processes, active_processes))
}

#[tauri::command]
#[specta::specta]
pub async fn pick_process_executable(app: tauri::AppHandle) -> CmdResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file();
    #[cfg(windows)]
    {
        dialog = dialog.add_filter("Executable", &["exe"]);
    }
    dialog.pick_file(move |picked| {
        let name = picked
            .and_then(|fp| fp.into_path().ok())
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let _ = tx.send(name);
    });
    Ok(rx.await.ok().flatten())
}

#[cfg(test)]
mod tests {
    use super::merge_and_sort_processes;

    #[test]
    fn merges_dedups_filters_noise_and_sorts_active_first() {
        let os = vec![
            ("svchost.exe".to_owned(), r"C:\Windows\System32\svchost.exe".to_owned()),
            ("clash-chain.exe".to_owned(), r"C:\Apps\clash-chain.exe".to_owned()),
            ("Code.exe".to_owned(), r"C:\Apps\Code.exe".to_owned()),
            ("code.exe".to_owned(), String::new()),
            ("Alpha.exe".to_owned(), String::new()),
        ];
        let active = vec![
            ("svchost.exe".to_owned(), String::new()),
            ("WeChat.exe".to_owned(), String::new()),
        ];

        let merged = merge_and_sort_processes(os, active);
        let names: Vec<(&str, bool)> = merged
            .iter()
            .map(|p| (p.name.as_str(), p.has_active_connection))
            .collect();
        // svchost.exe was kept because it had an active connection; clash-chain.exe excluded;
        // active items sorted first alphabetically, then inactive items alphabetically.
        assert_eq!(
            names,
            vec![
                ("svchost.exe", true),
                ("WeChat.exe", true),
                ("Alpha.exe", false),
                ("Code.exe", false),
            ]
        );
    }
}
