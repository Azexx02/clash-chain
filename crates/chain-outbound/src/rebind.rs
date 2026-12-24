use crate::asset::AssetPool;
use crate::error::ChainError;
use crate::model::{ChainWorkspaceConfig, ClaimTarget, Layer2Engine, OutboundTarget, RoutineRuleTarget};
use crate::rebind_cleanup::{
    prune_excluded_tokens, reconcile_custom_groups, reconcile_edges, reconcile_manual_path, reconcile_outbound_target,
    reconcile_sources,
};
use crate::telemetry::CompileAlert;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct RebindResult {
    pub alerts: Vec<CompileAlert>,
    pub changed: bool,
}

/// Parses persisted workspace YAML, seamlessly migrating legacy Mode 2B settings to Mode 2A.
pub fn parse_workspace_yaml_with_migration(raw: &str) -> Result<(ChainWorkspaceConfig, bool), ChainError> {
    let mut doc: serde_yaml_ng::Value = serde_yaml_ng::from_str(raw).map_err(|source| ChainError::YamlBoundary {
        context: "parsing chain_outbound.yaml".to_owned(),
        source,
    })?;
    let mut migrated = false;

    if let Some(routing) = doc.get_mut("routing").and_then(serde_yaml_ng::Value::as_mapping_mut) {
        let is_legacy_engine = routing
            .get("layer2Engine")
            .and_then(serde_yaml_ng::Value::as_mapping)
            .and_then(|m| m.get("type"))
            .and_then(serde_yaml_ng::Value::as_str)
            == Some("primarySubscription");
        if is_legacy_engine {
            let builtin =
                serde_yaml_ng::to_value(Layer2Engine::default()).map_err(|source| ChainError::YamlBoundary {
                    context: "migrating legacy layer2Engine".to_owned(),
                    source,
                })?;
            routing.insert(serde_yaml_ng::Value::from("layer2Engine"), builtin);
            migrated = true;
        }

        for field in ["defaultOutbound", "globalOutbound"] {
            let is_legacy_target = routing
                .get(field)
                .and_then(serde_yaml_ng::Value::as_mapping)
                .and_then(|m| m.get("kind"))
                .and_then(serde_yaml_ng::Value::as_str)
                == Some("primaryGroup");
            if is_legacy_target {
                let direct =
                    serde_yaml_ng::to_value(OutboundTarget::Direct).map_err(|source| ChainError::YamlBoundary {
                        context: format!("migrating legacy {field}"),
                        source,
                    })?;
                routing.insert(serde_yaml_ng::Value::from(field), direct);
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

/// Rebinds persisted references by `(source_id, fingerprint)` and prunes deleted upstream entries.
pub fn reconcile_workspace(workspace: &mut ChainWorkspaceConfig, pool: &AssetPool) -> RebindResult {
    let mut alerts = Vec::new();
    let mut changed = false;

    prune_excluded_tokens(&mut workspace.subscription_excluded_nodes, pool, &mut changed);
    prune_excluded_tokens(&mut workspace.excluded_relay_nodes, pool, &mut changed);
    reconcile_custom_groups(workspace, pool, &mut alerts, &mut changed);

    let group_names: HashMap<String, String> = workspace
        .custom_groups
        .iter()
        .map(|g| (g.id.clone(), g.name.clone()))
        .collect();
    let valid_group_ids: HashSet<String> = group_names.keys().cloned().collect();
    let board_names: HashMap<String, String> = workspace
        .boards
        .iter()
        .map(|b| (b.id.clone(), b.name.clone()))
        .collect();
    let mut empty_pkg_reported: HashSet<(String, String)> = HashSet::new();

    for board in &mut workspace.boards {
        reconcile_sources(
            &mut board.relay_pool.tier1_sources,
            pool,
            &group_names,
            &board.id,
            &board.name,
            &mut empty_pkg_reported,
            &mut alerts,
            &mut changed,
        );
        reconcile_sources(
            &mut board.relay_pool.tier2_sources,
            pool,
            &group_names,
            &board.id,
            &board.name,
            &mut empty_pkg_reported,
            &mut alerts,
            &mut changed,
        );
        reconcile_edges(
            &mut board.shared_edges,
            pool,
            &board.relay_pool,
            &valid_group_ids,
            &mut changed,
        );
    }

    for exit in &mut workspace.chain_exits {
        // Fixed exit nodes are never auto-pruned; compiler emits a single fail-closed EXIT_NODE_MISSING alert.
        if let Some(found) = pool.find_node(&exit.exit_node) {
            let updated = found.to_node_ref();
            if exit.exit_node != updated {
                exit.exit_node = updated;
                changed = true;
            }
        }
        let board_name = board_names
            .get(&exit.board_id)
            .map_or(exit.board_id.as_str(), String::as_str);
        reconcile_sources(
            &mut exit.relay_pool.tier1_sources,
            pool,
            &group_names,
            &exit.board_id,
            board_name,
            &mut empty_pkg_reported,
            &mut alerts,
            &mut changed,
        );
        reconcile_sources(
            &mut exit.relay_pool.tier2_sources,
            pool,
            &group_names,
            &exit.board_id,
            board_name,
            &mut empty_pkg_reported,
            &mut alerts,
            &mut changed,
        );
        if exit
            .manual_route
            .primary
            .as_mut()
            .is_some_and(|p| !reconcile_manual_path(p, pool, &mut changed))
        {
            exit.manual_route.primary = None;
            changed = true;
        }
        let before_backups = exit.manual_route.backups.len();
        exit.manual_route
            .backups
            .retain_mut(|b| reconcile_manual_path(b, pool, &mut changed));
        if exit.manual_route.backups.len() != before_backups {
            changed = true;
        }
        reconcile_edges(
            &mut exit.manual_route.edges,
            pool,
            &exit.relay_pool,
            &valid_group_ids,
            &mut changed,
        );
    }

    reconcile_routing_targets(workspace, pool, &valid_group_ids, &mut changed);
    RebindResult { alerts, changed }
}

fn reconcile_routing_targets(
    workspace: &mut ChainWorkspaceConfig,
    pool: &AssetPool,
    valid_group_ids: &HashSet<String>,
    changed: &mut bool,
) {
    reconcile_outbound_target(&mut workspace.routing.default_outbound, pool, valid_group_ids, changed);
    reconcile_outbound_target(&mut workspace.routing.global_outbound, pool, valid_group_ids, changed);

    for claim in &mut workspace.routing.layer1_claims {
        if let ClaimTarget::RegularNode { node } = &mut claim.target
            && let Some(found) = pool.find_node(node)
        {
            let updated = found.to_node_ref();
            if *node != updated {
                *node = updated;
                *changed = true;
            }
        }
    }
    let Layer2Engine::Builtin {
        rule_sets,
        subscription_policies,
        ..
    } = &mut workspace.routing.layer2_engine;
    for rs in rule_sets {
        if let RoutineRuleTarget::RegularNode { node } = &mut rs.target
            && let Some(found) = pool.find_node(node)
        {
            let updated = found.to_node_ref();
            if *node != updated {
                *node = updated;
                *changed = true;
            }
        }
    }
    let before_policies = subscription_policies.len();
    subscription_policies.retain(|policy| pool.subscription(&policy.source_id).is_some());
    if subscription_policies.len() != before_policies {
        *changed = true;
    }
    for policy in subscription_policies {
        for sg in &mut policy.specialized_groups {
            if let RoutineRuleTarget::RegularNode { node } = &mut sg.target
                && let Some(found) = pool.find_node(node)
            {
                let updated = found.to_node_ref();
                if *node != updated {
                    *node = updated;
                    *changed = true;
                }
            }
        }
        if let RoutineRuleTarget::RegularNode { node } = &mut policy.generic_main_target
            && let Some(found) = pool.find_node(node)
        {
            let updated = found.to_node_ref();
            if *node != updated {
                *node = updated;
                *changed = true;
            }
        }
    }
}

/// Rebinds persisted node references by `(source_id, fingerprint)` so node renames keep routes intact.
pub fn rebind_workspace(workspace: &mut ChainWorkspaceConfig, pool: &AssetPool) -> Vec<CompileAlert> {
    reconcile_workspace(workspace, pool).alerts
}
