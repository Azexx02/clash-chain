use crate::asset::AssetPool;
use crate::error::ChainError;
use crate::model::{
    ChainWorkspaceConfig, ClaimTarget, GraphEndpoint, Layer2Engine, ManualPathSpec, NodeRef, OutboundTarget,
    RelaySourceItem, RoutineRuleTarget,
};
use crate::telemetry::{AlertSeverity, CompileAlert};
use serde_yaml_ng::Value;
use std::collections::HashMap;

/// Parses persisted workspace YAML, seamlessly migrating legacy Mode 2B settings to Mode 2A.
pub fn parse_workspace_yaml_with_migration(raw: &str) -> Result<(ChainWorkspaceConfig, bool), ChainError> {
    let mut doc: Value = serde_yaml_ng::from_str(raw).map_err(|source| ChainError::YamlBoundary {
        context: "parsing chain_outbound.yaml".to_owned(),
        source,
    })?;
    let mut migrated = false;

    if let Some(routing) = doc.get_mut("routing").and_then(Value::as_mapping_mut) {
        let is_legacy_engine = routing
            .get("layer2Engine")
            .and_then(Value::as_mapping)
            .and_then(|m| m.get("type"))
            .and_then(Value::as_str)
            == Some("primarySubscription");
        if is_legacy_engine {
            let builtin =
                serde_yaml_ng::to_value(Layer2Engine::default()).map_err(|source| ChainError::YamlBoundary {
                    context: "migrating legacy layer2Engine".to_owned(),
                    source,
                })?;
            routing.insert(Value::from("layer2Engine"), builtin);
            migrated = true;
        }

        for field in ["defaultOutbound", "globalOutbound"] {
            let is_legacy_target = routing
                .get(field)
                .and_then(Value::as_mapping)
                .and_then(|m| m.get("kind"))
                .and_then(Value::as_str)
                == Some("primaryGroup");
            if is_legacy_target {
                let direct =
                    serde_yaml_ng::to_value(OutboundTarget::Direct).map_err(|source| ChainError::YamlBoundary {
                        context: format!("migrating legacy {field}"),
                        source,
                    })?;
                routing.insert(Value::from(field), direct);
                migrated = true;
            }
        }
    }

    let workspace: ChainWorkspaceConfig = if migrated {
        serde_yaml_ng::from_value(doc).map_err(|source| ChainError::YamlBoundary {
            context: "deserializing migrated chain_outbound.yaml".to_owned(),
            source,
        })?
    } else {
        serde_yaml_ng::from_str(raw).map_err(|source| ChainError::YamlBoundary {
            context: "deserializing chain_outbound.yaml".to_owned(),
            source,
        })?
    };

    Ok((workspace, migrated))
}

/// Rebinds persisted node references by `(source_id, fingerprint)` so node renames keep routes intact.
pub fn rebind_workspace(workspace: &mut ChainWorkspaceConfig, pool: &AssetPool) -> Vec<CompileAlert> {
    let mut alerts = Vec::new();
    let group_names: HashMap<String, String> = workspace
        .custom_groups
        .iter()
        .map(|g| (g.id.clone(), g.name.clone()))
        .collect();
    for exit in &mut workspace.chain_exits {
        rebind_node_ref(&mut exit.exit_node, pool, &mut alerts, Some(&exit.id), "exit");
        rebind_sources(
            &mut exit.relay_pool.tier1_sources,
            pool,
            &group_names,
            &mut alerts,
            &exit.id,
        );
        rebind_sources(
            &mut exit.relay_pool.tier2_sources,
            pool,
            &group_names,
            &mut alerts,
            &exit.id,
        );
        if let Some(primary) = &mut exit.manual_route.primary {
            rebind_manual_path(primary, pool, &mut alerts, &exit.id);
        }
        for backup in &mut exit.manual_route.backups {
            rebind_manual_path(backup, pool, &mut alerts, &exit.id);
        }
        for edge in &mut exit.manual_route.edges {
            if let GraphEndpoint::Node { node } = &mut edge.from {
                rebind_node_ref(node, pool, &mut alerts, Some(&exit.id), "graph_edge");
            }
            if let GraphEndpoint::Node { node } = &mut edge.to {
                rebind_node_ref(node, pool, &mut alerts, Some(&exit.id), "graph_edge");
            }
        }
    }

    for board in &mut workspace.boards {
        rebind_sources(
            &mut board.relay_pool.tier1_sources,
            pool,
            &group_names,
            &mut alerts,
            &board.id,
        );
        rebind_sources(
            &mut board.relay_pool.tier2_sources,
            pool,
            &group_names,
            &mut alerts,
            &board.id,
        );
        for edge in &mut board.shared_edges {
            if let GraphEndpoint::Node { node } = &mut edge.from {
                rebind_node_ref(node, pool, &mut alerts, None, "board_shared_edge");
            }
            if let GraphEndpoint::Node { node } = &mut edge.to {
                rebind_node_ref(node, pool, &mut alerts, None, "board_shared_edge");
            }
        }
    }

    for group in &mut workspace.custom_groups {
        for member in &mut group.members {
            rebind_node_ref(member, pool, &mut alerts, None, &group.id);
        }
    }

    for claim in &mut workspace.routing.layer1_claims {
        if let ClaimTarget::RegularNode { node } = &mut claim.target {
            rebind_node_ref(node, pool, &mut alerts, None, &claim.id);
        }
    }
    let Layer2Engine::Builtin {
        rule_sets,
        subscription_policies,
        ..
    } = &mut workspace.routing.layer2_engine;
    for rs in rule_sets {
        if let RoutineRuleTarget::RegularNode { node } = &mut rs.target {
            rebind_node_ref(node, pool, &mut alerts, None, &rs.name);
        }
    }
    for policy in subscription_policies {
        for sg in &mut policy.specialized_groups {
            if let RoutineRuleTarget::RegularNode { node } = &mut sg.target {
                rebind_node_ref(node, pool, &mut alerts, None, &sg.group_name);
            }
        }
        if let RoutineRuleTarget::RegularNode { node } = &mut policy.generic_main_target {
            rebind_node_ref(node, pool, &mut alerts, None, "generic_main_target");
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

fn rebind_sources(
    sources: &mut Vec<RelaySourceItem>,
    pool: &AssetPool,
    group_names: &HashMap<String, String>,
    alerts: &mut Vec<CompileAlert>,
    exit_id: &str,
) {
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
            RelaySourceItem::CustomGroup { group_id, label, .. } => {
                if let Some(name) = group_names.get(group_id) {
                    *label = name.clone();
                }
                kept.push(item);
            }
            RelaySourceItem::CustomPackage { nodes, .. } => {
                for node in nodes {
                    rebind_node_ref(node, pool, alerts, Some(exit_id), "custom_package");
                }
                kept.push(item);
            }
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
