use super::audit_process::{OsSocketProcessIndex, resolve_connection_process};
use super::chain::ConnectionAuditItem;
use crate::core::chain_runtime::ChainSnapshotView;
use chain_outbound::{ClaimMatch, CompiledRuleIndex, RoutingMode};
use std::collections::HashMap;
use tauri_plugin_mihomo::models::{Connection, ConnectionType};

pub(super) struct AuditLabelMaps<'a> {
    pub exit_names: HashMap<&'a str, &'a str>,
    pub sub_labels: HashMap<&'a str, &'a str>,
    pub group_labels: HashMap<String, String>,
    pub ruleset_names: HashMap<String, String>,
}

pub(super) fn format_outbound_proxy_name(raw: &str, sub_labels: &HashMap<&str, &str>) -> String {
    if let Some((source_id, node_name)) = raw.split_once("::")
        && let Some(label) = sub_labels.get(source_id)
    {
        return format!("{label} / {node_name}");
    }
    raw.to_owned()
}

pub(super) fn map_connection_audit(
    conn: Connection,
    snapshot: &ChainSnapshotView,
    labels: &AuditLabelMaps<'_>,
    rule_index: Option<&CompiledRuleIndex>,
    os_index: &mut Option<OsSocketProcessIndex>,
) -> ConnectionAuditItem {
    let resolved_process = resolve_connection_process(&conn, os_index);
    let chain_exit_id = conn.chains.iter().find_map(|c| {
        c.strip_prefix("_co.")
            .and_then(|rest| rest.strip_suffix(".sel"))
            .map(str::to_owned)
    });
    let outbound_label = if let Some(exit_id) = chain_exit_id.as_deref() {
        labels
            .exit_names
            .get(exit_id)
            .map_or_else(|| format!("🔒 {exit_id}"), |name| format!("🔒 {name}"))
    } else if let Some(label) = conn.chains.iter().find_map(|c| labels.group_labels.get(c).cloned()) {
        label
    } else {
        conn.chains.first().map_or_else(
            || "DIRECT".to_owned(),
            |raw| format_outbound_proxy_name(raw, &labels.sub_labels),
        )
    };
    let observed_exit_ip = chain_exit_id
        .as_deref()
        .and_then(|id| snapshot.telemetry.get(id))
        .and_then(|t| t.observed_exit_ip.clone());

    let matched_layer = classify_matched_layer(&conn, &resolved_process.name, snapshot, rule_index);
    let rule_payload = if conn.rule.eq_ignore_ascii_case("RuleSet") {
        labels
            .ruleset_names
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

pub(super) fn classify_matched_layer(
    conn: &Connection,
    resolved_process: &str,
    snapshot: &ChainSnapshotView,
    rule_index: Option<&CompiledRuleIndex>,
) -> String {
    if conn.rule.trim().is_empty()
        && (conn.metadata.connection_type == ConnectionType::INNER || conn.metadata.source_ip.trim().is_empty())
    {
        return "core_inner".to_owned();
    }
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
    if conn.rule.trim().is_empty() {
        return "core_inner".to_owned();
    }
    "layer2_builtin".to_owned()
}

#[cfg(test)]
mod tests {
    use super::{classify_matched_layer, format_outbound_proxy_name};
    use crate::core::chain_runtime::ChainSnapshotView;
    use chain_outbound::{BudgetStatusView, ChainWorkspaceConfig, RoutingMode};
    use std::collections::HashMap;
    use tauri_plugin_mihomo::models::{Connection, ConnectionMetaData, ConnectionType};

    fn dummy_snapshot(mode: RoutingMode) -> ChainSnapshotView {
        let mut workspace = ChainWorkspaceConfig::default();
        workspace.routing.mode = mode;
        ChainSnapshotView {
            workspace,
            subscriptions: Vec::new(),
            active_exit_ids: Vec::new(),
            telemetry: HashMap::new(),
            alerts: Vec::new(),
            global_bypass_warning: None,
            probe_port: 17899,
            budget: BudgetStatusView {
                per_exit_used_bytes: HashMap::new(),
                per_exit_limit_bytes: 0,
                global_used_bytes: 0,
                global_limit_bytes: 0,
            },
        }
    }

    #[test]
    fn formats_namespaced_proxy_with_subscription_label() {
        let labels = HashMap::from([("R6Bm1w3mf4rY", "喵喵 - Nachoneko")]);
        assert_eq!(
            format_outbound_proxy_name("R6Bm1w3mf4rY::🇹🇼 [A] TW 家宽", &labels),
            "喵喵 - Nachoneko / 🇹🇼 [A] TW 家宽"
        );
        assert_eq!(format_outbound_proxy_name("DIRECT", &labels), "DIRECT");
        assert_eq!(
            format_outbound_proxy_name("UnknownSrc::Node", &labels),
            "UnknownSrc::Node"
        );
    }

    #[test]
    fn classifies_inner_connection_without_rule_as_core_inner() {
        let inner = Connection {
            metadata: ConnectionMetaData {
                connection_type: ConnectionType::INNER,
                ..ConnectionMetaData::default()
            },
            rule: String::new(),
            rule_payload: String::new(),
            ..Connection::default()
        };
        assert_eq!(
            classify_matched_layer(&inner, "", &dummy_snapshot(RoutingMode::Rule), None),
            "core_inner"
        );
        assert_eq!(
            classify_matched_layer(&inner, "", &dummy_snapshot(RoutingMode::Global), None),
            "core_inner"
        );

        let mut inner_with_rule = inner;
        inner_with_rule.rule = "Match".to_owned();
        assert_eq!(
            classify_matched_layer(&inner_with_rule, "", &dummy_snapshot(RoutingMode::Rule), None),
            "layer3_default"
        );
    }
}
