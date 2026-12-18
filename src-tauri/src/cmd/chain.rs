use super::audit_process::{OsSocketProcessIndex, resolve_connection_process};
use super::{CmdResult, StringifyErr as _, coded_error};
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{
    ChainExitConfig, ClaimMatch, ClientRoutingConfig, CustomProxyGroup, ExitIpCheckResult, ManualScanReport, NodeRef,
    OutboundTarget, ProbeSettings, RoutingMode, WorkbenchBoard,
};
use std::collections::HashMap;
use tauri_plugin_mihomo::models::Connection;

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionAuditItem {
    pub id: String,
    pub process: String,
    pub process_path: String,
    pub process_source: String,
    pub inbound_type: String,
    pub host: String,
    pub destination_ip: String,
    pub destination_port: String,
    pub network: String,
    pub matched_layer: String,
    pub rule: String,
    pub rule_payload: String,
    pub outbound_label: String,
    pub chain_exit_id: Option<String>,
    pub observed_exit_ip: Option<String>,
    pub upload: u64,
    pub download: u64,
}

#[tauri::command]
#[specta::specta]
pub async fn get_chain_snapshot() -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .snapshot()
        .await
        .map_err(|e| coded_error("CHAIN_SNAPSHOT_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn save_routing_config(routing: ClientRoutingConfig) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .save_routing(routing)
        .await
        .map_err(|e| coded_error("CHAIN_ROUTING_SAVE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn switch_default_outbound(target: OutboundTarget) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .switch_default_outbound(target)
        .await
        .map_err(|e| coded_error("CHAIN_OUTBOUND_SWITCH_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn switch_routing_mode(mode: RoutingMode) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .switch_routing_mode(mode)
        .await
        .map_err(|e| coded_error("CHAIN_MODE_SWITCH_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn upsert_chain_exit(exit: ChainExitConfig) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .upsert_exit(exit)
        .await
        .map_err(|e| coded_error("CHAIN_EXIT_UPSERT_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn delete_chain_exit(exit_id: String) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .delete_exit(&exit_id)
        .await
        .map_err(|e| coded_error("CHAIN_EXIT_DELETE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn toggle_chain_exit_pause(exit_id: String, paused: bool) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .toggle_exit_pause(&exit_id, paused)
        .await
        .map_err(|e| coded_error("CHAIN_EXIT_PAUSE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn verify_chain_exit_ip(exit_id: String) -> CmdResult<ExitIpCheckResult> {
    ChainRuntimeService::global()
        .verify_exit_ip(&exit_id)
        .await
        .map_err(|e| coded_error("CHAIN_IP_VERIFY_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn save_probe_settings(probe: ProbeSettings) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .save_probe_settings(probe)
        .await
        .map_err(|e| coded_error("CHAIN_PROBE_SAVE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn scan_chain_exit(exit_id: String) -> CmdResult<ManualScanReport> {
    ChainRuntimeService::global()
        .scan_exit(&exit_id)
        .await
        .map_err(|e| coded_error("CHAIN_SCAN_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_chain_scan(exit_id: String) -> CmdResult<()> {
    ChainRuntimeService::global().cancel_scan(&exit_id).await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn apply_chain_exit_path(exit_id: String, path_obj: String) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .apply_scanned_path(&exit_id, &path_obj)
        .await
        .map_err(|e| coded_error("CHAIN_PATH_APPLY_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn import_local_profile_file() -> CmdResult<bool> {
    ChainRuntimeService::global()
        .import_local_profile_file()
        .await
        .map_err(|e| coded_error("PROFILE_IMPORT_FILE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn get_node_delays() -> CmdResult<HashMap<String, u32>> {
    ChainRuntimeService::global()
        .get_node_delays()
        .await
        .map_err(|e| coded_error("CHAIN_NODE_DELAYS_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn probe_node_delays(nodes: Vec<NodeRef>) -> CmdResult<HashMap<String, Option<u32>>> {
    ChainRuntimeService::global()
        .probe_node_delays(nodes)
        .await
        .map_err(|e| coded_error("CHAIN_NODE_PROBE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn set_excluded_relay_nodes(excluded: Vec<String>) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .set_excluded_relay_nodes(excluded)
        .await
        .map_err(|e| coded_error("CHAIN_EXCLUDES_SAVE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn set_subscription_excluded_nodes(excluded: Vec<String>) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .set_subscription_excluded_nodes(excluded)
        .await
        .map_err(|e| coded_error("CHAIN_SUB_EXCLUDES_SAVE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn save_custom_proxy_groups(groups: Vec<CustomProxyGroup>) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .save_custom_proxy_groups(groups)
        .await
        .map_err(|e| coded_error("CHAIN_GROUPS_SAVE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn save_workbench_boards(
    boards: Vec<WorkbenchBoard>,
    exits: Vec<ChainExitConfig>,
) -> CmdResult<ChainSnapshotView> {
    ChainRuntimeService::global()
        .save_workbench_boards(boards, exits)
        .await
        .map_err(|e| coded_error("CHAIN_BOARDS_SAVE_FAILED", format!("{e:#}")))
}

#[tauri::command]
#[specta::specta]
pub async fn get_active_connections_audit() -> CmdResult<Vec<ConnectionAuditItem>> {
    let runtime = ChainRuntimeService::global();
    let snapshot = runtime.snapshot().await.stringify_err()?;
    let rule_index = runtime.last_rule_index().await;
    let connections = Handle::mihomo().get_connections().await.stringify_err()?;
    let exit_names: HashMap<&str, &str> = snapshot
        .workspace
        .chain_exits
        .iter()
        .map(|e| (e.id.as_str(), e.display_name.as_str()))
        .collect();
    let (group_labels, ruleset_names) = super::chain_rules::build_audit_label_maps(&snapshot);

    let mut os_index = None;
    Ok(connections
        .connections
        .unwrap_or_default()
        .into_iter()
        .map(|c| {
            map_connection_audit(
                c,
                &snapshot,
                &exit_names,
                &group_labels,
                &ruleset_names,
                rule_index.as_ref(),
                &mut os_index,
            )
        })
        .collect())
}

fn map_connection_audit(
    conn: Connection,
    snapshot: &ChainSnapshotView,
    exit_names: &HashMap<&str, &str>,
    group_labels: &HashMap<String, String>,
    ruleset_names: &HashMap<String, String>,
    rule_index: Option<&chain_outbound::CompiledRuleIndex>,
    os_index: &mut Option<OsSocketProcessIndex>,
) -> ConnectionAuditItem {
    let resolved_process = resolve_connection_process(&conn, os_index);
    let chain_exit_id = conn.chains.iter().find_map(|c| {
        c.strip_prefix("_co.")
            .and_then(|rest| rest.strip_suffix(".sel"))
            .map(str::to_owned)
    });
    let outbound_label = if let Some(exit_id) = chain_exit_id.as_deref() {
        exit_names
            .get(exit_id)
            .map_or_else(|| format!("🔒 {exit_id}"), |name| format!("🔒 {name}"))
    } else if let Some(label) = conn.chains.iter().find_map(|c| group_labels.get(c).cloned()) {
        label
    } else {
        conn.chains.first().cloned().unwrap_or_else(|| "DIRECT".to_owned())
    };
    let observed_exit_ip = chain_exit_id
        .as_deref()
        .and_then(|id| snapshot.telemetry.get(id))
        .and_then(|t| t.observed_exit_ip.clone());

    let matched_layer = classify_matched_layer(&conn, &resolved_process.name, snapshot, rule_index);
    let rule_payload = if conn.rule.eq_ignore_ascii_case("RuleSet") {
        ruleset_names
            .get(conn.rule_payload.trim())
            .cloned()
            .unwrap_or(conn.rule_payload)
    } else {
        conn.rule_payload
    };
    let host = if conn.metadata.host.is_empty() {
        conn.metadata.destination_ip.clone()
    } else {
        conn.metadata.host
    };

    ConnectionAuditItem {
        id: conn.id,
        process: resolved_process.name,
        process_path: resolved_process.path,
        process_source: resolved_process.source.to_owned(),
        inbound_type: conn.metadata.connection_type.as_str().to_owned(),
        host,
        destination_ip: conn.metadata.destination_ip,
        destination_port: conn.metadata.destination_port,
        network: conn.metadata.network.as_str().to_owned(),
        matched_layer,
        rule: conn.rule,
        rule_payload,
        outbound_label,
        chain_exit_id,
        observed_exit_ip,
        upload: conn.upload,
        download: conn.download,
    }
}

fn classify_matched_layer(
    conn: &Connection,
    resolved_process: &str,
    snapshot: &ChainSnapshotView,
    rule_index: Option<&chain_outbound::CompiledRuleIndex>,
) -> String {
    if snapshot.workspace.routing.mode == RoutingMode::Global {
        return "global".to_owned();
    }
    if conn.rule == "Match" {
        return "layer3_default".to_owned();
    }
    if let Some(layer) = rule_index.and_then(|idx| idx.classify(&conn.rule, &conn.rule_payload)) {
        return layer.to_owned();
    }
    if (conn.chains.iter().any(|c| c == "DIRECT")
        && (conn.rule_payload.contains("/8")
            || conn.rule_payload.contains("::1/")
            || conn.rule_payload.contains("fc00::")
            || conn.rule_payload.contains("fe80::")))
        || conn.rule_payload.contains("192.168.")
    {
        return "system_bypass".to_owned();
    }
    let hit_claim = snapshot
        .workspace
        .routing
        .layer1_claims
        .iter()
        .filter(|c| c.enabled)
        .any(|c| match &c.match_rule {
            ClaimMatch::Process(p) => p.eq_ignore_ascii_case(resolved_process),
            ClaimMatch::Domain(d) => {
                let norm = d
                    .trim()
                    .trim_start_matches("*.")
                    .trim_start_matches("+.")
                    .trim_start_matches('.');
                !norm.is_empty() && (conn.rule_payload.contains(norm) || conn.metadata.host.contains(norm))
            }
            ClaimMatch::Ip(ip) => conn.rule_payload.contains(ip.as_str()),
            ClaimMatch::ServicePack(_) => false,
        });
    if hit_claim {
        return "layer1_claim".to_owned();
    }
    "layer2_builtin".to_owned()
}
