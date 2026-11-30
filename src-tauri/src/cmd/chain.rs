use super::{CmdResult, StringifyErr as _, coded_error};
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{
    ChainExitConfig, ClientRoutingConfig, ExitIpCheckResult, OutboundTarget, ProbeSettings, RoutingMode,
};
use std::collections::HashMap;
use tauri_plugin_mihomo::models::Connection;

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionAuditItem {
    pub id: String,
    pub process: String,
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
pub async fn get_active_connections_audit() -> CmdResult<Vec<ConnectionAuditItem>> {
    let snapshot = ChainRuntimeService::global().snapshot().await.stringify_err()?;
    let connections = Handle::mihomo().get_connections().await.stringify_err()?;
    let exit_names: HashMap<&str, &str> = snapshot
        .workspace
        .chain_exits
        .iter()
        .map(|e| (e.id.as_str(), e.display_name.as_str()))
        .collect();

    let items = connections
        .connections
        .unwrap_or_default()
        .into_iter()
        .map(|conn| map_connection_audit(conn, &snapshot, &exit_names))
        .collect();
    Ok(items)
}

fn map_connection_audit(
    conn: Connection,
    snapshot: &ChainSnapshotView,
    exit_names: &HashMap<&str, &str>,
) -> ConnectionAuditItem {
    let chain_exit_id = conn.chains.iter().find_map(|c| {
        c.strip_prefix("_co.")
            .and_then(|rest| rest.strip_suffix(".sel"))
            .map(str::to_owned)
    });
    let outbound_label = if let Some(exit_id) = chain_exit_id.as_deref() {
        exit_names
            .get(exit_id)
            .map_or_else(|| format!("🔒 {exit_id}"), |name| format!("🔒 {name}"))
    } else {
        conn.chains.first().cloned().unwrap_or_else(|| "DIRECT".to_owned())
    };
    let observed_exit_ip = chain_exit_id
        .as_deref()
        .and_then(|id| snapshot.telemetry.get(id))
        .and_then(|t| t.observed_exit_ip.clone());

    let matched_layer = classify_matched_layer(&conn, &snapshot.workspace.routing.mode);
    let host = if conn.metadata.host.is_empty() {
        conn.metadata.destination_ip.clone()
    } else {
        conn.metadata.host
    };

    ConnectionAuditItem {
        id: conn.id,
        process: conn.metadata.process,
        host,
        destination_ip: conn.metadata.destination_ip,
        destination_port: conn.metadata.destination_port,
        network: conn.metadata.network.as_str().to_owned(),
        matched_layer,
        rule: conn.rule,
        rule_payload: conn.rule_payload,
        outbound_label,
        chain_exit_id,
        observed_exit_ip,
        upload: conn.upload,
        download: conn.download,
    }
}

fn classify_matched_layer(conn: &Connection, mode: &RoutingMode) -> String {
    if *mode == RoutingMode::Global {
        return "global".to_owned();
    }
    if conn.rule == "Match" {
        return "layer3_default".to_owned();
    }
    if conn.chains.iter().any(|c| c == "DIRECT") && conn.rule_payload.contains("/8")
        || conn.rule_payload.contains("192.168.")
    {
        return "system_bypass".to_owned();
    }
    if conn.rule == "GeoSite" || conn.rule == "GeoIP" {
        return "layer2_builtin".to_owned();
    }
    "layer1_claim".to_owned()
}
