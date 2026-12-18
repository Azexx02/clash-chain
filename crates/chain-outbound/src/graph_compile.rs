use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::{CompiledPath, build_compiled_path, push_unique_path};
use crate::graph_chain::{
    collect_backward_anchored_chains, collect_coupled_chains, collect_forward_anchored_chains, combine_priority,
    distinct_nodes, emit_endpoint_chain, origin_for,
};
use crate::model::{ChainExitConfig, GraphEndpoint, ManualEdgePriority, ManualGraphEdge, RelayTierMode};
use crate::pool_expand::{expand_sources_filtered, resolve_endpoint_nodes, same_single_package_only};
use crate::prune::{SPLIT_MAX_2HOP_PATHS, UNIFIED_MAX_2HOP_PATHS, collect_auto_paths};
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};

pub(crate) fn has_custom_anchored_routes(exit: &ChainExitConfig) -> bool {
    exit.manual_route
        .edges
        .iter()
        .any(|e| e.from == GraphEndpoint::Local || e.to == GraphEndpoint::Exit)
        || exit
            .manual_route
            .primary
            .iter()
            .chain(exit.manual_route.backups.iter())
            .any(|s| s.mode != crate::model::ManualPathMode::FixedSegment)
}

pub(crate) fn compile_graph_paths(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) -> bool {
    let edges = &exit.manual_route.edges;
    if edges.is_empty() {
        return false;
    }

    let mut direct_edges = Vec::new();
    let mut entry_edges = Vec::new();
    let mut exit_edges = Vec::new();
    let mut mid_edges = Vec::new();
    for edge in edges {
        if edge.from == GraphEndpoint::Local && edge.to == GraphEndpoint::Exit {
            direct_edges.push(edge);
        } else if edge.from == GraphEndpoint::Local {
            entry_edges.push(edge);
        } else if edge.to == GraphEndpoint::Exit {
            exit_edges.push(edge);
        } else {
            mid_edges.push(edge);
        }
    }
    direct_edges.sort_by_key(|e| matches!(e.priority, ManualEdgePriority::Backup));
    entry_edges.sort_by_key(|e| matches!(e.priority, ManualEdgePriority::Backup));
    exit_edges.sort_by_key(|e| matches!(e.priority, ManualEdgePriority::Backup));

    for edge in direct_edges {
        if edge.priority == ManualEdgePriority::Priority {
            push_unique_path(
                out,
                seen,
                build_compiled_path(exit, origin_for(edge.priority), Vec::new()),
            );
        }
    }

    if entry_edges.is_empty() && exit_edges.is_empty() {
        compile_coupled_segments_case(exit, pool, workspace_excluded, &mid_edges, seen, out);
        return true;
    }

    compile_anchored_case(
        exit,
        pool,
        workspace_excluded,
        &entry_edges,
        &exit_edges,
        &mid_edges,
        seen,
        out,
    );
    for edge in edges.iter().filter(|e| {
        e.from == GraphEndpoint::Local && e.to == GraphEndpoint::Exit && e.priority == ManualEdgePriority::Backup
    }) {
        push_unique_path(
            out,
            seen,
            build_compiled_path(exit, origin_for(edge.priority), Vec::new()),
        );
    }
    if !exit.manual_route.strict_manual_only {
        collect_auto_paths(exit, pool, workspace_excluded, &HashMap::new(), seen, out);
    }
    true
}

fn compile_coupled_segments_case(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    mid_edges: &[&ManualGraphEdge],
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let mut coupled_map: HashMap<(String, String), HashSet<(String, String)>> = HashMap::new();
    for edge in mid_edges {
        let from_nodes = resolve_endpoint_nodes(&edge.from, exit, pool, workspace_excluded);
        let to_nodes = resolve_endpoint_nodes(&edge.to, exit, pool, workspace_excluded);
        for u in &from_nodes {
            for v in &to_nodes {
                if distinct_nodes(u, v)
                    && !same_single_package_only(&u.source_id, &u.fingerprint, &v.source_id, &v.fingerprint, exit, pool)
                {
                    coupled_map
                        .entry((u.source_id.clone(), u.fingerprint.clone()))
                        .or_default()
                        .insert((v.source_id.clone(), v.fingerprint.clone()));
                }
            }
        }
    }

    let max_hops = usize::from(exit.relay_pool.max_hops.max(1));
    let chains = collect_coupled_chains(mid_edges, max_hops);
    let limit = if exit.relay_pool.tier_mode == RelayTierMode::Split2Tier {
        SPLIT_MAX_2HOP_PATHS
    } else {
        UNIFIED_MAX_2HOP_PATHS
    };
    for (chain, prio) in &chains {
        if *prio == ManualEdgePriority::Priority {
            emit_endpoint_chain(
                exit,
                pool,
                workspace_excluded,
                chain,
                PathOrigin::ManualPrimary,
                limit,
                seen,
                out,
            );
        }
    }

    // Emit unconstrained 1-hop auto paths (uncapped by entry domain) before backup coupled multi-hop paths.
    let rp = &exit.relay_pool;
    let tier1 = expand_sources_filtered(
        &rp.tier1_sources,
        &rp.exclude,
        workspace_excluded,
        0,
        &exit.exit_node,
        pool,
    );
    for r1 in &tier1 {
        let key = (r1.source_id.clone(), r1.fingerprint.clone());
        if !coupled_map.contains_key(&key) {
            push_unique_path(
                out,
                seen,
                build_compiled_path(exit, PathOrigin::Auto1Hop, vec![r1.to_node_ref()]),
            );
        }
    }

    for (chain, prio) in &chains {
        if *prio == ManualEdgePriority::Backup {
            emit_endpoint_chain(
                exit,
                pool,
                workspace_excluded,
                chain,
                PathOrigin::Auto2Hop,
                limit,
                seen,
                out,
            );
        }
    }
    collect_auto_paths(exit, pool, workspace_excluded, &coupled_map, seen, out);
}

#[allow(clippy::too_many_arguments)]
fn compile_anchored_case(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    entry_edges: &[&ManualGraphEdge],
    exit_edges: &[&ManualGraphEdge],
    mid_edges: &[&ManualGraphEdge],
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let max_hops = usize::from(exit.relay_pool.max_hops.max(1));
    let auto_max_hops = usize::from(exit.relay_pool.effective_auto_max_hops());
    let limit = if exit.relay_pool.tier_mode == RelayTierMode::Split2Tier {
        SPLIT_MAX_2HOP_PATHS
    } else {
        UNIFIED_MAX_2HOP_PATHS
    };
    let tail_pool = resolve_pool_side(exit, pool, workspace_excluded, true);
    let head_pool = resolve_pool_side(exit, pool, workspace_excluded, false);

    for e in entry_edges {
        let heads = resolve_endpoint_nodes(&e.to, exit, pool, workspace_excluded);
        if max_hops >= 2 && mid_edges.iter().any(|m| m.from == e.to) {
            for (chain, prio) in collect_forward_anchored_chains(
                &e.to,
                e.priority,
                mid_edges,
                exit_edges,
                exit,
                pool,
                workspace_excluded,
                max_hops,
            ) {
                emit_endpoint_chain(
                    exit,
                    pool,
                    workspace_excluded,
                    &chain,
                    origin_for(prio),
                    limit,
                    seen,
                    out,
                );
            }
            continue;
        }
        if exit_edges.is_empty() {
            let origin = origin_for(e.priority);
            emit_single_manual(exit, &heads, origin, seen, out);
            if auto_max_hops >= 2 {
                emit_paired_manual(exit, pool, &heads, &tail_pool, origin, limit, seen, out);
            }
            continue;
        }
        for xe in exit_edges {
            let origin = origin_for(combine_priority(e.priority, xe.priority));
            if xe.from == e.to {
                emit_single_manual(exit, &heads, origin, seen, out);
            } else if max_hops >= 2 {
                let tails = resolve_endpoint_nodes(&xe.from, exit, pool, workspace_excluded);
                emit_paired_manual(exit, pool, &heads, &tails, origin, limit, seen, out);
            }
        }
    }
    if !entry_edges.is_empty() {
        return;
    }

    for xe in exit_edges {
        let tails = resolve_endpoint_nodes(&xe.from, exit, pool, workspace_excluded);
        if max_hops >= 2 && mid_edges.iter().any(|m| m.to == xe.from) {
            for (chain, prio) in collect_backward_anchored_chains(&xe.from, xe.priority, mid_edges, max_hops) {
                emit_endpoint_chain(
                    exit,
                    pool,
                    workspace_excluded,
                    &chain,
                    origin_for(prio),
                    limit,
                    seen,
                    out,
                );
            }
        } else {
            let origin = origin_for(xe.priority);
            emit_single_manual(exit, &tails, origin, seen, out);
            if auto_max_hops >= 2 {
                emit_paired_manual(exit, pool, &head_pool, &tails, origin, limit, seen, out);
            }
        }
    }
}

fn resolve_pool_side<'a>(
    exit: &ChainExitConfig,
    pool: &'a AssetPool,
    workspace_excluded: &HashSet<&str>,
    tail: bool,
) -> Vec<&'a PhysicalNode> {
    let rp = &exit.relay_pool;
    let sources = if tail && rp.tier_mode == RelayTierMode::Split2Tier {
        &rp.tier2_sources
    } else {
        &rp.tier1_sources
    };
    expand_sources_filtered(
        sources,
        &rp.exclude,
        workspace_excluded,
        rp.max_per_entry,
        &exit.exit_node,
        pool,
    )
}

fn emit_single_manual(
    exit: &ChainExitConfig,
    nodes: &[&PhysicalNode],
    origin: PathOrigin,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    for n in nodes {
        push_unique_path(out, seen, build_compiled_path(exit, origin, vec![n.to_node_ref()]));
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_paired_manual(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    heads: &[&PhysicalNode],
    tails: &[&PhysicalNode],
    origin: PathOrigin,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let mut count = 0usize;
    for h in heads {
        for t in tails {
            if count >= limit {
                return;
            }
            if !distinct_nodes(h, t)
                || same_single_package_only(&h.source_id, &h.fingerprint, &t.source_id, &t.fingerprint, exit, pool)
            {
                continue;
            }
            let path = build_compiled_path(exit, origin, vec![h.to_node_ref(), t.to_node_ref()]);
            if push_unique_path(out, seen, path) {
                count += 1;
            }
        }
    }
}
