use crate::asset::AssetPool;
use crate::error::ChainError;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainExitConfig, GraphEndpoint, ManualGraphEdge, RelaySourceItem, RelayTierMode};
use crate::pool_expand::expand_sources_filtered;
use std::collections::{HashMap, HashSet};

pub(crate) fn validate_graph_edges(exit: &ChainExitConfig, pool: &AssetPool) -> Result<(), ChainError> {
    let edges = &exit.manual_route.edges;
    if edges.is_empty() {
        return Ok(());
    }
    for edge in edges {
        validate_single_edge(exit, edge, pool)?;
    }
    ensure_acyclic(exit, edges)
}

fn validate_single_edge(exit: &ChainExitConfig, edge: &ManualGraphEdge, pool: &AssetPool) -> Result<(), ChainError> {
    if edge.from == edge.to {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: "graph edge cannot form a self-loop".to_owned(),
        });
    }
    if edge.from == GraphEndpoint::Exit || edge.to == GraphEndpoint::Local {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: "graph edge must flow forward toward exit".to_owned(),
        });
    }
    check_endpoint_node(exit, &edge.from)?;
    check_endpoint_node(exit, &edge.to)?;

    if let (GraphEndpoint::Node { node: a }, GraphEndpoint::Node { node: b }) = (&edge.from, &edge.to)
        && (a.fingerprint == b.fingerprint || (!a.entry_domain.is_empty() && a.entry_domain == b.entry_domain))
    {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: format!("edge chains conflicting or duplicate relays '{}'", a.display_name),
        });
    }

    if exit.relay_pool.tier_mode == RelayTierMode::Split2Tier {
        validate_split_edge(exit, edge, pool)?;
    }
    Ok(())
}

fn check_endpoint_node(exit: &ChainExitConfig, ep: &GraphEndpoint) -> Result<(), ChainError> {
    let GraphEndpoint::Node { node } = ep else {
        return Ok(());
    };
    if node.display_name.starts_with(RESERVED_OBJECT_PREFIX) {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: format!("route references reserved internal proxy '{}'", node.display_name),
        });
    }
    if node.identity_key() == exit.exit_node.identity_key() || node.fingerprint == exit.exit_node.fingerprint {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: format!("route cannot loop exit node '{}' as relay", node.display_name),
        });
    }
    Ok(())
}

fn validate_split_edge(exit: &ChainExitConfig, edge: &ManualGraphEdge, pool: &AssetPool) -> Result<(), ChainError> {
    let t1_keys = source_node_keys(&exit.relay_pool.tier1_sources, &exit.relay_pool.exclude, exit, pool);
    let t2_keys = source_node_keys(&exit.relay_pool.tier2_sources, &exit.relay_pool.exclude, exit, pool);
    let tier_of = |ep: &GraphEndpoint| -> (bool, bool) {
        endpoint_tiers(
            ep,
            &exit.relay_pool.tier1_sources,
            &exit.relay_pool.tier2_sources,
            &t1_keys,
            &t2_keys,
        )
    };

    if edge.from == GraphEndpoint::Local && edge.to != GraphEndpoint::Exit {
        let (in_t1, in_t2) = tier_of(&edge.to);
        if !in_t1 && in_t2 {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: "in split_2tier mode, Local cannot connect directly to a Tier 2 node".to_owned(),
            });
        }
    } else if edge.from != GraphEndpoint::Local && edge.to != GraphEndpoint::Exit {
        let (from_t1, from_t2) = tier_of(&edge.from);
        let (to_t1, to_t2) = tier_of(&edge.to);
        if (!from_t1 && from_t2) || (!to_t2 && to_t1) {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: "in split_2tier mode, relay-to-relay edge must flow from Tier 1 to Tier 2".to_owned(),
            });
        }
    }
    Ok(())
}

fn source_node_keys(
    sources: &[RelaySourceItem],
    global_exclude: &[String],
    exit: &ChainExitConfig,
    pool: &AssetPool,
) -> HashSet<(String, String)> {
    expand_sources_filtered(
        sources,
        global_exclude,
        &HashSet::new(),
        exit.relay_pool.max_per_entry,
        &exit.exit_node,
        pool,
    )
    .into_iter()
    .map(|n| (n.source_id.clone(), n.fingerprint.clone()))
    .collect()
}

fn endpoint_tiers(
    ep: &GraphEndpoint,
    t1_sources: &[RelaySourceItem],
    t2_sources: &[RelaySourceItem],
    t1_keys: &HashSet<(String, String)>,
    t2_keys: &HashSet<(String, String)>,
) -> (bool, bool) {
    match ep {
        GraphEndpoint::Node { node } => {
            let key = (node.source_id.clone(), node.fingerprint.clone());
            (t1_keys.contains(&key), t2_keys.contains(&key))
        }
        GraphEndpoint::Subscription { source_id, instance_id } => (
            t1_sources.iter().any(|s| {
                matches!(
                    s,
                    RelaySourceItem::Subscription { source_id: sid, instance_id: iid, .. }
                        if sid == source_id && iid == instance_id
                )
            }),
            t2_sources.iter().any(|s| {
                matches!(
                    s,
                    RelaySourceItem::Subscription { source_id: sid, instance_id: iid, .. }
                        if sid == source_id && iid == instance_id
                )
            }),
        ),
        GraphEndpoint::Group {
            source_id,
            group_name,
            instance_id,
        } => (
            t1_sources.iter().any(|s| {
                matches!(
                    s,
                    RelaySourceItem::Group { source_id: sid, group_name: g, instance_id: iid, .. }
                        if sid == source_id && g == group_name && iid == instance_id
                )
            }),
            t2_sources.iter().any(|s| {
                matches!(
                    s,
                    RelaySourceItem::Group { source_id: sid, group_name: g, instance_id: iid, .. }
                        if sid == source_id && g == group_name && iid == instance_id
                )
            }),
        ),
        GraphEndpoint::Local | GraphEndpoint::Exit => (false, false),
    }
}

fn ensure_acyclic(exit: &ChainExitConfig, edges: &[ManualGraphEdge]) -> Result<(), ChainError> {
    let mut adj: HashMap<&GraphEndpoint, Vec<&GraphEndpoint>> = HashMap::new();
    for edge in edges {
        adj.entry(&edge.from).or_default().push(&edge.to);
    }
    let mut state: HashMap<&GraphEndpoint, u8> = HashMap::new();
    for node in adj.keys().copied() {
        if has_cycle(node, &adj, &mut state) {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: "manual graph contains a directed cycle".to_owned(),
            });
        }
    }
    Ok(())
}

fn has_cycle<'a>(
    node: &'a GraphEndpoint,
    adj: &HashMap<&'a GraphEndpoint, Vec<&'a GraphEndpoint>>,
    state: &mut HashMap<&'a GraphEndpoint, u8>,
) -> bool {
    match state.get(node).copied() {
        Some(1) => return true,
        Some(2) => return false,
        _ => {}
    }
    state.insert(node, 1);
    if let Some(neighbors) = adj.get(node) {
        for next in neighbors {
            if has_cycle(next, adj, state) {
                return true;
            }
        }
    }
    state.insert(node, 2);
    false
}
