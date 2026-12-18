use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::{CompiledPath, build_compiled_path, push_unique_path};
use crate::model::ChainExitConfig;
use crate::pool_expand::{nodes_conflict_for_chain, same_single_package_only};
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_pruned_2hop(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    s1: &[&PhysicalNode],
    s2: &[&PhysicalNode],
    coupled_next: &HashMap<(String, String), HashSet<(String, String)>>,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    emit_pruned_multi_hop(exit, pool, &[s1, s2], coupled_next, limit, seen, out);
}

const UNIFIED_MAX_K_MID: usize = 4;
const UNIFIED_MAX_3HOP_PATHS: usize = 6;
const UNIFIED_MAX_4HOP_PATHS: usize = 4;

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_unified_multi_hop(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    tier1: &[&PhysicalNode],
    s1: &[&PhysicalNode],
    s2: &[&PhysicalNode],
    coupled_next: &HashMap<(String, String), HashSet<(String, String)>>,
    effective_auto: u8,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    if effective_auto < 3 {
        return;
    }
    let mid = select_mid_pool(tier1, s1, s2, UNIFIED_MAX_K_MID);
    emit_pruned_multi_hop(
        exit,
        pool,
        &[s1, &mid, s2],
        coupled_next,
        UNIFIED_MAX_3HOP_PATHS,
        seen,
        out,
    );
    if effective_auto >= 4 {
        emit_pruned_multi_hop(
            exit,
            pool,
            &[s1, &mid, &mid, s2],
            coupled_next,
            UNIFIED_MAX_4HOP_PATHS,
            seen,
            out,
        );
    }
}

pub(crate) fn select_mid_pool<'a>(
    tier1: &[&'a PhysicalNode],
    s1: &[&PhysicalNode],
    s2: &[&PhysicalNode],
    max_count: usize,
) -> Vec<&'a PhysicalNode> {
    let avoid: HashSet<&str> = s1.iter().chain(s2.iter()).map(|n| n.entry_domain.as_str()).collect();
    let mut picked = Vec::with_capacity(max_count);
    let mut used_domains = HashSet::new();
    for prefer_avoid in [false, true] {
        for &node in tier1 {
            if picked.len() >= max_count {
                return picked;
            }
            if avoid.contains(node.entry_domain.as_str()) != prefer_avoid {
                continue;
            }
            if used_domains.insert(node.entry_domain.as_str()) {
                picked.push(node);
            }
        }
    }
    picked
}

pub(crate) fn emit_pruned_multi_hop(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    slot_pools: &[&[&PhysicalNode]],
    coupled_next: &HashMap<(String, String), HashSet<(String, String)>>,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    if slot_pools.is_empty() || slot_pools.iter().any(|p| p.is_empty()) {
        return;
    }
    let ctx = MultiAutoCtx {
        exit,
        pool,
        slot_pools,
        coupled_next,
        limit,
    };
    let mut chosen = Vec::with_capacity(slot_pools.len());
    let mut emitted = 0usize;
    emit_multi_rec(&ctx, &mut chosen, &mut emitted, seen, out);
}

struct MultiAutoCtx<'a> {
    exit: &'a ChainExitConfig,
    pool: &'a AssetPool,
    slot_pools: &'a [&'a [&'a PhysicalNode]],
    coupled_next: &'a HashMap<(String, String), HashSet<(String, String)>>,
    limit: usize,
}

fn emit_multi_rec<'a>(
    ctx: &MultiAutoCtx<'a>,
    chosen: &mut Vec<&'a PhysicalNode>,
    emitted: &mut usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    if *emitted >= ctx.limit {
        return;
    }
    let depth = chosen.len();
    if depth == ctx.slot_pools.len() {
        let hops = chosen.iter().map(|n| n.to_node_ref()).collect();
        if push_unique_path(out, seen, build_compiled_path(ctx.exit, PathOrigin::Auto2Hop, hops)) {
            *emitted += 1;
        }
        return;
    }
    for &cand in ctx.slot_pools[depth] {
        if *emitted >= ctx.limit {
            return;
        }
        let conflict = chosen.iter().any(|prev| {
            nodes_conflict_for_chain(
                &prev.source_id,
                &prev.fingerprint,
                &prev.raw_name,
                &prev.entry_domain,
                &cand.source_id,
                &cand.fingerprint,
                &cand.raw_name,
                &cand.entry_domain,
            )
        });
        if conflict {
            continue;
        }
        if let Some(&prev) = chosen.last() {
            if same_single_package_only(
                &prev.source_id,
                &prev.fingerprint,
                &cand.source_id,
                &cand.fingerprint,
                ctx.exit,
                ctx.pool,
            ) {
                continue;
            }
            let prev_key = (prev.source_id.clone(), prev.fingerprint.clone());
            if let Some(allowed) = ctx.coupled_next.get(&prev_key)
                && !allowed.contains(&(cand.source_id.clone(), cand.fingerprint.clone()))
            {
                continue;
            }
        }
        chosen.push(cand);
        emit_multi_rec(ctx, chosen, emitted, seen, out);
        chosen.pop();
    }
}
