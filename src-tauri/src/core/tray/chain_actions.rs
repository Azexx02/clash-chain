use super::menu_def::MenuIds;
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use chain_outbound::{OutboundTarget, RoutingMode};
use clash_verge_logging::{Type, logging};

pub(super) const CHAIN_EXIT_PREFIX: &str = "chain_exit:";
pub(super) const CHAIN_GROUP_PREFIX: &str = "chain_group:";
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
        OutboundTarget::CustomGroup { group_id } => snap
            .workspace
            .custom_groups
            .iter()
            .find(|g| g.id == *group_id)
            .map_or_else(|| format!("⚙ {group_id}"), |g| format!("⚙ {}", g.name)),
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

async fn resolve_menu_outbound_target(service: &ChainRuntimeService, id: &str) -> Option<OutboundTarget> {
    if id == CHAIN_DIRECT_ID {
        return Some(OutboundTarget::Direct);
    }
    if let Some(exit_id) = id.strip_prefix(CHAIN_EXIT_PREFIX) {
        return Some(OutboundTarget::ChainExit {
            exit_id: exit_id.to_owned(),
        });
    }
    if let Some(group_id) = id.strip_prefix(CHAIN_GROUP_PREFIX) {
        return Some(OutboundTarget::CustomGroup {
            group_id: group_id.to_owned(),
        });
    }
    let (source_id, fingerprint) = id.strip_prefix(CHAIN_NODE_PREFIX)?.split_once('|')?;
    let snap = service.snapshot().await.ok()?;
    let node = snap
        .subscriptions
        .iter()
        .flat_map(|s| s.nodes.iter())
        .find(|n| n.source_id == source_id && n.fingerprint == fingerprint)?
        .clone();
    Some(OutboundTarget::RegularNode { node })
}

pub(super) async fn handle_chain_menu_event(id: &str) -> bool {
    let service = ChainRuntimeService::global();
    match id {
        MenuIds::RULE_MODE => {
            if let Err(err) = service.switch_routing_mode(RoutingMode::Rule).await {
                logging!(error, Type::Tray, "Tray switch to Rule mode failed: {err:#}");
            }
        }
        MenuIds::GLOBAL_MODE => {
            if let Err(err) = service.switch_routing_mode(RoutingMode::Global).await {
                logging!(error, Type::Tray, "Tray switch to Global mode failed: {err:#}");
            }
        }
        _ => {
            let Some(target) = resolve_menu_outbound_target(service, id).await else {
                return false;
            };
            if let Err(err) = service.switch_default_outbound(target).await {
                logging!(error, Type::Tray, "Tray switch outbound '{id}' failed: {err:#}");
            }
        }
    }
    true
}
