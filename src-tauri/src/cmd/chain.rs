use super::audit_map::{AuditLabelMaps, map_connection_audit};
use super::{CmdResult, StringifyErr as _, coded_error};
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{
    ChainExitConfig, ClientRoutingConfig, CustomProxyGroup, ExitIpCheckResult, ManualScanReport, NodeRef,
    OutboundTarget, ProbeSettings, RoutingMode, WorkbenchBoard,
};
use std::collections::HashMap;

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
    let sub_labels: HashMap<&str, &str> = snapshot
        .subscriptions
        .iter()
        .map(|s| (s.source_id.as_str(), s.label.as_str()))
        .collect();
    let (group_labels, ruleset_names) = super::chain_rules::build_audit_label_maps(&snapshot);
    let labels = AuditLabelMaps {
        exit_names,
        sub_labels,
        group_labels,
        ruleset_names,
    };

    let mut os_index = None;
    Ok(connections
        .connections
        .unwrap_or_default()
        .into_iter()
        .map(|c| map_connection_audit(c, &snapshot, &labels, rule_index.as_ref(), &mut os_index))
        .collect())
}
