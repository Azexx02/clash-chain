use super::menu_def::MenuIds;
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use chain_outbound::{OutboundTarget, RoutingMode};
use clash_verge_logging::{Type, logging};

pub(super) const CHAIN_EXIT_PREFIX: &str = "chain_exit:";
pub(super) const CHAIN_DIRECT_ID: &str = "chain_direct";
pub(super) const CHAIN_NODE_PREFIX: &str = "chain_node:";

pub(super) fn describe_outbound(snap: &ChainSnapshotView, target: &OutboundTarget) -> String {
    match target {
        OutboundTarget::ChainExit { exit_id } => snap
            .workspace
            .chain_exits
            .iter()
            .find(|e| e.id == *exit_id)
            .map_or_else(|| format!("🔒 {exit_id}"), |e| format!("🔒 {}", e.display_name)),
        OutboundTarget::RegularNode { node } => node.display_name.clone(),
        OutboundTarget::Direct => "DIRECT".to_owned(),
    }
}

pub(super) fn build_chain_tooltip(
    version: &str,
    snapshot: Option<&ChainSnapshotView>,
    system_proxy: bool,
    tun_mode: bool,
) -> String {
    let switch_str = |flag: bool| if flag { "on" } else { "off" };
    let (mode_label, outbound_label) = match snapshot {
        Some(snap) => {
            let is_global = snap.workspace.routing.mode == RoutingMode::Global;
            let target = if is_global {
                &snap.workspace.routing.global_outbound
            } else {
                &snap.workspace.routing.default_outbound
            };
            (
                if is_global { "全局模式" } else { "规则模式" },
                describe_outbound(snap, target),
            )
        }
        None => ("规则模式", "未加载".to_owned()),
    };
    format!(
        "Clash Chain {version}\n模式: {mode_label}\n出口: {outbound_label}\n系统代理: {}\nTUN: {}",
        switch_str(system_proxy),
        switch_str(tun_mode),
    )
}

pub(super) async fn handle_chain_menu_event(id: &str) -> bool {
    let service = ChainRuntimeService::global();
    match id {
        MenuIds::RULE_MODE => {
            if let Err(err) = service.switch_routing_mode(RoutingMode::Rule).await {
                logging!(error, Type::Tray, "Tray switch to Rule mode failed: {err:#}");
            }
            true
        }
        MenuIds::GLOBAL_MODE => {
            if let Err(err) = service.switch_routing_mode(RoutingMode::Global).await {
                logging!(error, Type::Tray, "Tray switch to Global mode failed: {err:#}");
            }
            true
        }
        CHAIN_DIRECT_ID => {
            if let Err(err) = service.switch_default_outbound(OutboundTarget::Direct).await {
                logging!(error, Type::Tray, "Tray switch outbound to DIRECT failed: {err:#}");
            }
            true
        }
        _ if id.starts_with(CHAIN_EXIT_PREFIX) => {
            if let Some(exit_id) = id.strip_prefix(CHAIN_EXIT_PREFIX)
                && let Err(err) = service
                    .switch_default_outbound(OutboundTarget::ChainExit {
                        exit_id: exit_id.to_owned(),
                    })
                    .await
            {
                logging!(error, Type::Tray, "Tray switch exit '{exit_id}' failed: {err:#}");
            }
            true
        }
        _ if id.starts_with(CHAIN_NODE_PREFIX) => {
            if let Some(rest) = id.strip_prefix(CHAIN_NODE_PREFIX)
                && let Some((source_id, fingerprint)) = rest.split_once('|')
                && let Ok(snap) = service.snapshot().await
                && let Some(node) = snap
                    .subscriptions
                    .iter()
                    .flat_map(|s| s.nodes.iter())
                    .find(|n| n.source_id == source_id && n.fingerprint == fingerprint)
                    .cloned()
                && let Err(err) = service
                    .switch_default_outbound(OutboundTarget::RegularNode { node })
                    .await
            {
                logging!(error, Type::Tray, "Tray switch regular node failed: {err:#}");
            }
            true
        }
        _ => false,
    }
}
