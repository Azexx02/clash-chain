use crate::asset::AssetPool;
use crate::model::{ChainWorkspaceConfig, ClaimTarget, ManualPathSpec, NodeRef, OutboundTarget, RelaySourceItem};
use crate::telemetry::{AlertSeverity, CompileAlert};

/// Rebinds persisted node references by `(source_id, fingerprint)` so node renames keep routes intact.
pub fn rebind_workspace(workspace: &mut ChainWorkspaceConfig, pool: &AssetPool) -> Vec<CompileAlert> {
    let mut alerts = Vec::new();
    for exit in &mut workspace.chain_exits {
        rebind_node_ref(&mut exit.exit_node, pool, &mut alerts, Some(&exit.id), "exit");
        rebind_sources(&mut exit.relay_pool.tier1_sources, pool, &mut alerts, &exit.id);
        rebind_sources(&mut exit.relay_pool.tier2_sources, pool, &mut alerts, &exit.id);
        if let Some(primary) = &mut exit.manual_route.primary {
            rebind_manual_path(primary, pool, &mut alerts, &exit.id);
        }
        for backup in &mut exit.manual_route.backups {
            rebind_manual_path(backup, pool, &mut alerts, &exit.id);
        }
    }

    for claim in &mut workspace.routing.layer1_claims {
        if let ClaimTarget::RegularNode { node } = &mut claim.target {
            rebind_node_ref(node, pool, &mut alerts, None, &claim.id);
        }
    }
    if let OutboundTarget::RegularNode { node } = &mut workspace.routing.default_outbound {
        rebind_node_ref(node, pool, &mut alerts, None, "default_outbound");
    }
    if let OutboundTarget::RegularNode { node } = &mut workspace.routing.global_outbound {
        rebind_node_ref(node, pool, &mut alerts, None, "global_outbound");
    }
    alerts
}

fn rebind_sources(sources: &mut Vec<RelaySourceItem>, pool: &AssetPool, alerts: &mut Vec<CompileAlert>, exit_id: &str) {
    let mut kept = Vec::with_capacity(sources.len());
    for mut item in sources.drain(..) {
        match &mut item {
            RelaySourceItem::Node { node } => {
                if let Some(resolved) = pool.find_node(node) {
                    *node = resolved.to_node_ref();
                    kept.push(item);
                } else {
                    alerts.push(CompileAlert {
                        code: "RELAY_NODE_MISSING".to_owned(),
                        severity: AlertSeverity::Warning,
                        message: format!(
                            "Relay node '{}' is no longer in source '{}' and was skipped",
                            node.display_name, node.source_id
                        ),
                        exit_id: Some(exit_id.to_owned()),
                        claim_id: None,
                    });
                }
            }
            RelaySourceItem::Subscription { source_id, label, .. } => {
                if let Some(sub) = pool.subscription(source_id) {
                    *label = sub.label.clone();
                }
                kept.push(item);
            }
            RelaySourceItem::Group { .. } => kept.push(item),
        }
    }
    *sources = kept;
}

fn rebind_manual_path(path: &mut ManualPathSpec, pool: &AssetPool, alerts: &mut Vec<CompileAlert>, exit_id: &str) {
    for hop in &mut path.hops {
        rebind_node_ref(hop, pool, alerts, Some(exit_id), "manual_hop");
    }
}

fn rebind_node_ref(
    node: &mut NodeRef,
    pool: &AssetPool,
    alerts: &mut Vec<CompileAlert>,
    exit_id: Option<&str>,
    role: &str,
) {
    if let Some(found) = pool.find_node(node) {
        *node = found.to_node_ref();
        return;
    }
    alerts.push(CompileAlert {
        code: "NODE_MISSING".to_owned(),
        severity: if role == "exit" {
            AlertSeverity::Error
        } else {
            AlertSeverity::Warning
        },
        message: format!(
            "Referenced node '{}' ({role}) missing from source '{}'",
            node.display_name, node.source_id
        ),
        exit_id: exit_id.map(str::to_owned),
        claim_id: None,
    });
}
