use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::{CompiledPath, build_compiled_path, push_unique_path};
use crate::model::{ChainExitConfig, GraphEndpoint, ManualEdgePriority, ManualGraphEdge};
use crate::pool_expand::{nodes_conflict_for_chain, resolve_endpoint_nodes, same_single_package_only};
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};

pub(crate) const fn origin_for(priority: ManualEdgePriority) -> PathOrigin {
    match priority {
        ManualEdgePriority::Priority => PathOrigin::ManualPrimary,
        ManualEdgePriority::Backup => PathOrigin::ManualBackup,
    }
}

pub(crate) const fn combine_priority(a: ManualEdgePriority, b: ManualEdgePriority) -> ManualEdgePriority {
    if matches!((a, b), (ManualEdgePriority::Priority, ManualEdgePriority::Priority)) {
        ManualEdgePriority::Priority
    } else {
        ManualEdgePriority::Backup
    }
}

pub(crate) fn distinct_nodes(a: &PhysicalNode, b: &PhysicalNode) -> bool {
    !nodes_conflict_for_chain(
        &a.source_id,
        &a.fingerprint,
        &a.raw_name,
        &a.entry_domain,
        &b.source_id,
        &b.fingerprint,
        &b.raw_name,
        &b.entry_domain,
    )
}

fn build_mid_adj<'a>(
    mid_edges: &[&'a ManualGraphEdge],
    forward: bool,
) -> HashMap<&'a GraphEndpoint, Vec<&'a ManualGraphEdge>> {
    let mut sorted = mid_edges.to_vec();
    sorted.sort_by_key(|e| matches!(e.priority, ManualEdgePriority::Backup));
    let mut adj: HashMap<&GraphEndpoint, Vec<&ManualGraphEdge>> = HashMap::new();
    for edge in sorted {
        let key = if forward { &edge.from } else { &edge.to };
        adj.entry(key).or_default().push(edge);
    }
    adj
}

pub(crate) fn collect_coupled_chains<'a>(
    mid_edges: &[&'a ManualGraphEdge],
    max_hops: usize,
) -> Vec<(Vec<&'a GraphEndpoint>, ManualEdgePriority)> {
    if max_hops < 2 || mid_edges.is_empty() {
        return Vec::new();
    }
    let outgoing = build_mid_adj(mid_edges, true);
    let has_incoming: HashSet<&GraphEndpoint> = mid_edges.iter().map(|e| &e.to).collect();
    let mut seen_starts: HashSet<&GraphEndpoint> = HashSet::new();
    let mut results = Vec::new();
    for edge in mid_edges {
        if !has_incoming.contains(&edge.from) && seen_starts.insert(&edge.from) {
            let mut chain = vec![&edge.from];
            dfs_coupled(
                &edge.from,
                ManualEdgePriority::Priority,
                &mut chain,
                &outgoing,
                max_hops,
                &mut results,
            );
        }
    }
    results.sort_by_key(|(_, prio)| matches!(prio, ManualEdgePriority::Backup));
    results
}

fn dfs_coupled<'a>(
    cur: &'a GraphEndpoint,
    prio: ManualEdgePriority,
    chain: &mut Vec<&'a GraphEndpoint>,
    outgoing: &HashMap<&'a GraphEndpoint, Vec<&'a ManualGraphEdge>>,
    max_hops: usize,
    out: &mut Vec<(Vec<&'a GraphEndpoint>, ManualEdgePriority)>,
) {
    let nexts = outgoing.get(cur).map_or(&[][..], Vec::as_slice);
    let next_candidates: Vec<&ManualGraphEdge> = nexts.iter().copied().filter(|m| !chain.contains(&&m.to)).collect();
    if chain.len() >= max_hops || next_candidates.is_empty() {
        if chain.len() >= 2 {
            out.push((chain.clone(), prio));
        }
        return;
    }
    for edge in next_candidates {
        let next_prio = if chain.len() == 1 {
            edge.priority
        } else {
            combine_priority(prio, edge.priority)
        };
        chain.push(&edge.to);
        dfs_coupled(&edge.to, next_prio, chain, outgoing, max_hops, out);
        chain.pop();
    }
}

struct ForwardCtx<'a> {
    outgoing: HashMap<&'a GraphEndpoint, Vec<&'a ManualGraphEdge>>,
    exit_edges: &'a [&'a ManualGraphEdge],
    exit: &'a ChainExitConfig,
    pool: &'a AssetPool,
    workspace_excluded: &'a HashSet<&'a str>,
    max_hops: usize,
}

fn narrow_exit_match<'a>(
    cur: &'a GraphEndpoint,
    xe_from: &'a GraphEndpoint,
    ctx: &ForwardCtx<'a>,
) -> Option<&'a GraphEndpoint> {
    if cur == xe_from {
        return Some(cur);
    }
    let cur_nodes = resolve_endpoint_nodes(cur, ctx.exit, ctx.pool, ctx.workspace_excluded);
    let xe_nodes = resolve_endpoint_nodes(xe_from, ctx.exit, ctx.pool, ctx.workspace_excluded);
    let overlaps = cur_nodes.iter().any(|a| {
        xe_nodes
            .iter()
            .any(|b| a.source_id == b.source_id && a.fingerprint == b.fingerprint)
    });
    overlaps.then_some(if xe_nodes.len() <= cur_nodes.len() {
        xe_from
    } else {
        cur
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_forward_anchored_chains<'a>(
    start: &'a GraphEndpoint,
    start_prio: ManualEdgePriority,
    mid_edges: &[&'a ManualGraphEdge],
    exit_edges: &'a [&'a ManualGraphEdge],
    exit: &'a ChainExitConfig,
    pool: &'a AssetPool,
    workspace_excluded: &'a HashSet<&'a str>,
    max_hops: usize,
) -> Vec<(Vec<&'a GraphEndpoint>, ManualEdgePriority)> {
    let ctx = ForwardCtx {
        outgoing: build_mid_adj(mid_edges, true),
        exit_edges,
        exit,
        pool,
        workspace_excluded,
        max_hops,
    };
    let mut chain = vec![start];
    let mut results = Vec::new();
    dfs_forward_anchored(start, start_prio, &mut chain, &ctx, &mut results);
    results
}

fn dfs_forward_anchored<'a>(
    cur: &'a GraphEndpoint,
    prio: ManualEdgePriority,
    chain: &mut Vec<&'a GraphEndpoint>,
    ctx: &ForwardCtx<'a>,
    out: &mut Vec<(Vec<&'a GraphEndpoint>, ManualEdgePriority)>,
) {
    let matching_exits: Vec<(&ManualGraphEdge, &'a GraphEndpoint)> = ctx
        .exit_edges
        .iter()
        .copied()
        .filter_map(|xe| narrow_exit_match(cur, &xe.from, ctx).map(|ep| (xe, ep)))
        .collect();
    for (xe, matched_ep) in &matching_exits {
        let mut matched_chain = chain.clone();
        if let Some(last) = matched_chain.last_mut() {
            *last = matched_ep;
        }
        out.push((matched_chain, combine_priority(prio, xe.priority)));
    }

    let next_candidates: Vec<&ManualGraphEdge> = if chain.len() >= ctx.max_hops {
        Vec::new()
    } else {
        ctx.outgoing
            .get(cur)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .copied()
            .filter(|m| !chain.contains(&&m.to))
            .collect()
    };
    if !next_candidates.is_empty() {
        for edge in next_candidates {
            chain.push(&edge.to);
            dfs_forward_anchored(&edge.to, combine_priority(prio, edge.priority), chain, ctx, out);
            chain.pop();
        }
        return;
    }

    if matching_exits.is_empty() {
        if ctx.exit_edges.is_empty() {
            out.push((chain.clone(), prio));
        } else if chain.len() < ctx.max_hops {
            for xe in ctx.exit_edges {
                if !chain.contains(&&xe.from) {
                    let mut full = chain.clone();
                    full.push(&xe.from);
                    out.push((full, combine_priority(prio, xe.priority)));
                }
            }
        } else if chain.len() >= 2 {
            out.push((chain.clone(), prio));
        }
    }
}

pub(crate) fn collect_backward_anchored_chains<'a>(
    end: &'a GraphEndpoint,
    end_prio: ManualEdgePriority,
    mid_edges: &[&'a ManualGraphEdge],
    max_hops: usize,
) -> Vec<(Vec<&'a GraphEndpoint>, ManualEdgePriority)> {
    let incoming = build_mid_adj(mid_edges, false);
    let mut rev_chain = vec![end];
    let mut results = Vec::new();
    dfs_backward_anchored(end, end_prio, &mut rev_chain, &incoming, max_hops, &mut results);
    results
}

fn dfs_backward_anchored<'a>(
    cur: &'a GraphEndpoint,
    prio: ManualEdgePriority,
    rev_chain: &mut Vec<&'a GraphEndpoint>,
    incoming: &HashMap<&'a GraphEndpoint, Vec<&'a ManualGraphEdge>>,
    max_hops: usize,
    out: &mut Vec<(Vec<&'a GraphEndpoint>, ManualEdgePriority)>,
) {
    let prev_candidates: Vec<&ManualGraphEdge> = incoming
        .get(cur)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .copied()
        .filter(|m| !rev_chain.contains(&&m.from))
        .collect();
    if rev_chain.len() >= max_hops || prev_candidates.is_empty() {
        let mut forward = rev_chain.clone();
        forward.reverse();
        out.push((forward, prio));
        return;
    }
    for edge in prev_candidates {
        rev_chain.push(&edge.from);
        dfs_backward_anchored(
            &edge.from,
            combine_priority(prio, edge.priority),
            rev_chain,
            incoming,
            max_hops,
            out,
        );
        rev_chain.pop();
    }
}

struct EmitCtx<'a> {
    exit: &'a ChainExitConfig,
    pool: &'a AssetPool,
    hop_pools: Vec<Vec<&'a PhysicalNode>>,
    origin: PathOrigin,
    limit: usize,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_endpoint_chain(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    chain: &[&GraphEndpoint],
    origin: PathOrigin,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let hop_pools: Vec<Vec<&PhysicalNode>> = chain
        .iter()
        .map(|ep| resolve_endpoint_nodes(ep, exit, pool, workspace_excluded))
        .collect();
    if hop_pools.is_empty() || hop_pools.iter().any(Vec::is_empty) {
        return;
    }
    let ctx = EmitCtx {
        exit,
        pool,
        hop_pools,
        origin,
        limit,
    };
    let mut chosen: Vec<&PhysicalNode> = Vec::with_capacity(ctx.hop_pools.len());
    let mut count = 0usize;
    emit_chain_rec(&ctx, &mut chosen, &mut count, seen, out);
}

fn emit_chain_rec<'a>(
    ctx: &EmitCtx<'a>,
    chosen: &mut Vec<&'a PhysicalNode>,
    count: &mut usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    if *count >= ctx.limit {
        return;
    }
    let depth = chosen.len();
    if depth == ctx.hop_pools.len() {
        let hops = chosen.iter().map(|n| n.to_node_ref()).collect();
        if push_unique_path(out, seen, build_compiled_path(ctx.exit, ctx.origin, hops)) {
            *count += 1;
        }
        return;
    }
    for &cand in &ctx.hop_pools[depth] {
        if *count >= ctx.limit {
            return;
        }
        if chosen.iter().any(|prev| !distinct_nodes(prev, cand)) {
            continue;
        }
        if let Some(&prev) = chosen.last()
            && same_single_package_only(
                &prev.source_id,
                &prev.fingerprint,
                &cand.source_id,
                &cand.fingerprint,
                ctx.exit,
                ctx.pool,
            )
        {
            continue;
        }
        chosen.push(cand);
        emit_chain_rec(ctx, chosen, count, seen, out);
        chosen.pop();
    }
}
