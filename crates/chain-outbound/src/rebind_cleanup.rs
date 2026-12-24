use crate::asset::AssetPool;
use crate::model::{
    ChainWorkspaceConfig, GraphEndpoint, ManualGraphEdge, ManualPathSpec, NodeRef, OutboundTarget, RelayPoolConfig,
    RelaySourceItem,
};
use crate::telemetry::{AlertSeverity, CompileAlert};
use std::collections::{HashMap, HashSet};

pub(crate) fn rebind_or_prune_node(node: &mut NodeRef, pool: &AssetPool, changed: &mut bool) -> bool {
    if let Some(found) = pool.find_node(node) {
        let updated = found.to_node_ref();
        if *node != updated {
            *node = updated;
            *changed = true;
        }
        return true;
    }
    !pool.is_source_prunable(&node.source_id)
}

pub(crate) fn prune_excluded_tokens(tokens: &mut Vec<String>, pool: &AssetPool, changed: &mut bool) {
    let before = tokens.len();
    tokens.retain(|token| {
        let Some((source_id, fp)) = token.split_once(':') else {
            return false;
        };
        if !pool.is_source_prunable(source_id) {
            return true;
        }
        pool.find_by_key(source_id, fp).is_some()
    });
    if tokens.len() != before {
        *changed = true;
    }
}

pub(crate) fn reconcile_custom_groups(
    workspace: &mut ChainWorkspaceConfig,
    pool: &AssetPool,
    alerts: &mut Vec<CompileAlert>,
    changed: &mut bool,
) {
    let valid_exit_ids: HashSet<String> = workspace.chain_exits.iter().map(|e| e.id.clone()).collect();
    for group in &mut workspace.custom_groups {
        let before_members = group.members.len();
        group
            .members
            .retain_mut(|member| rebind_or_prune_node(member, pool, changed));
        if group.members.len() != before_members {
            *changed = true;
        }
        let before_exits = group.exit_ids.len();
        group.exit_ids.retain(|eid| valid_exit_ids.contains(eid));
        if group.exit_ids.len() != before_exits {
            *changed = true;
        }
        if group.members.is_empty() && group.exit_ids.is_empty() {
            alerts.push(CompileAlert {
                code: "CUSTOM_GROUP_EMPTY".to_owned(),
                severity: AlertSeverity::Warning,
                message: format!("自定义代理组「{}」的所有成员均已失效或移除", group.name),
                exit_id: None,
                claim_id: None,
                nav_section: Some("subscriptions".to_owned()),
                board_id: None,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn reconcile_sources(
    sources: &mut Vec<RelaySourceItem>,
    pool: &AssetPool,
    group_names: &HashMap<String, String>,
    board_id: &str,
    board_name: &str,
    empty_pkg_reported: &mut HashSet<(String, String)>,
    alerts: &mut Vec<CompileAlert>,
    changed: &mut bool,
) {
    let mut kept = Vec::with_capacity(sources.len());
    for mut item in sources.drain(..) {
        match &mut item {
            RelaySourceItem::Node { node } => {
                if rebind_or_prune_node(node, pool, changed) {
                    kept.push(item);
                } else {
                    *changed = true;
                }
            }
            RelaySourceItem::Subscription { source_id, label, .. } => {
                if let Some(sub) = pool.subscription(source_id) {
                    if *label != sub.label {
                        *label = sub.label.clone();
                        *changed = true;
                    }
                    kept.push(item);
                } else {
                    *changed = true;
                }
            }
            RelaySourceItem::Group {
                source_id, group_name, ..
            } => {
                let keep = if !pool.is_source_prunable(source_id) {
                    true
                } else {
                    pool.subscription(source_id)
                        .is_some_and(|sub| sub.groups.iter().any(|g| g.group_name == *group_name))
                };
                if keep {
                    kept.push(item);
                } else {
                    *changed = true;
                }
            }
            RelaySourceItem::CustomGroup { group_id, label, .. } => {
                if let Some(name) = group_names.get(group_id) {
                    if label != name {
                        *label = name.clone();
                        *changed = true;
                    }
                    kept.push(item);
                } else {
                    *changed = true;
                }
            }
            RelaySourceItem::CustomPackage {
                package_id,
                label,
                nodes,
                ..
            } => {
                let before = nodes.len();
                nodes.retain_mut(|node| rebind_or_prune_node(node, pool, changed));
                if nodes.len() != before {
                    *changed = true;
                }
                if nodes.is_empty() && empty_pkg_reported.insert((board_id.to_owned(), package_id.clone())) {
                    alerts.push(CompileAlert {
                        code: "CUSTOM_PACKAGE_EMPTY".to_owned(),
                        severity: AlertSeverity::Warning,
                        message: format!("拓扑组「{board_name}」中的自定义节点包「{label}」已无可用节点"),
                        exit_id: None,
                        claim_id: None,
                        nav_section: Some("workbench".to_owned()),
                        board_id: Some(board_id.to_owned()),
                    });
                }
                kept.push(item);
            }
        }
    }
    *sources = kept;
}

pub(crate) fn endpoint_valid(
    ep: &mut GraphEndpoint,
    pool: &AssetPool,
    relay_pool: &RelayPoolConfig,
    valid_group_ids: &HashSet<String>,
    changed: &mut bool,
) -> bool {
    match ep {
        GraphEndpoint::Local | GraphEndpoint::Exit => true,
        GraphEndpoint::Node { node } => rebind_or_prune_node(node, pool, changed),
        GraphEndpoint::Subscription { source_id, .. } => pool.subscription(source_id).is_some(),
        GraphEndpoint::Group {
            source_id, group_name, ..
        } => {
            !pool.is_source_prunable(source_id)
                || pool
                    .subscription(source_id)
                    .is_some_and(|sub| sub.groups.iter().any(|g| g.group_name == *group_name))
        }
        GraphEndpoint::CustomGroup { group_id, .. } => valid_group_ids.contains(group_id),
        GraphEndpoint::CustomPackage {
            package_id,
            instance_id,
        } => relay_pool
            .tier1_sources
            .iter()
            .chain(relay_pool.tier2_sources.iter())
            .any(|src| {
                matches!(
                    src,
                    RelaySourceItem::CustomPackage {
                        package_id: pid,
                        instance_id: iid,
                        ..
                    } if pid == package_id && iid == instance_id
                )
            }),
    }
}

pub(crate) fn reconcile_edges(
    edges: &mut Vec<ManualGraphEdge>,
    pool: &AssetPool,
    relay_pool: &RelayPoolConfig,
    valid_group_ids: &HashSet<String>,
    changed: &mut bool,
) {
    let before = edges.len();
    edges.retain_mut(|edge| {
        endpoint_valid(&mut edge.from, pool, relay_pool, valid_group_ids, changed)
            && endpoint_valid(&mut edge.to, pool, relay_pool, valid_group_ids, changed)
    });
    if edges.len() != before {
        *changed = true;
    }
}

pub(crate) fn reconcile_manual_path(path: &mut ManualPathSpec, pool: &AssetPool, changed: &mut bool) -> bool {
    for hop in &mut path.hops {
        if !rebind_or_prune_node(hop, pool, changed) {
            return false;
        }
    }
    true
}

pub(crate) fn reconcile_outbound_target(
    target: &mut OutboundTarget,
    pool: &AssetPool,
    valid_group_ids: &HashSet<String>,
    changed: &mut bool,
) {
    match target {
        OutboundTarget::RegularNode { node } => {
            if !rebind_or_prune_node(node, pool, changed) {
                *target = OutboundTarget::Direct;
                *changed = true;
            }
        }
        OutboundTarget::CustomGroup { group_id } => {
            if !valid_group_ids.contains(group_id) {
                *target = OutboundTarget::Direct;
                *changed = true;
            }
        }
        OutboundTarget::ChainExit { .. } | OutboundTarget::Direct => {}
    }
}
