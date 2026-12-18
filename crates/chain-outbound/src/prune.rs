use crate::asset::{AssetPool, PhysicalNode};
use crate::cluster::{CompilePathHints, select_smart_2hop_pools};
use crate::dag::{CompiledPath, build_compiled_path, push_unique_path};
use crate::graph_compile::{compile_graph_paths, has_custom_anchored_routes};
use crate::model::{
    ChainExitConfig, DirectToExitPolicy, ManualPathMode, ManualPathSpec, NodeRef, RelayPoolConfig, RelaySourceItem,
    RelayTierMode,
};
use crate::pool_expand::{expand_sources_filtered, hop_conflicts_with_node};
use crate::prune_2hop::{emit_pruned_2hop, emit_unified_multi_hop};
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};

const UNIFIED_MAX_K1: usize = 3;
const UNIFIED_MAX_K2: usize = 3;
pub(crate) const UNIFIED_MAX_2HOP_PATHS: usize = 9;
pub(crate) const SPLIT_MAX_2HOP_PATHS: usize = 16;

#[must_use]
pub fn build_exit_paths(exit: &ChainExitConfig, pool: &AssetPool) -> Vec<CompiledPath> {
    build_exit_paths_with_hints(exit, pool, &[], &CompilePathHints::default())
}

#[must_use]
pub fn build_exit_paths_with_excludes(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &[String],
) -> Vec<CompiledPath> {
    build_exit_paths_with_hints(exit, pool, workspace_excluded, &CompilePathHints::default())
}

#[must_use]
pub fn build_exit_paths_with_hints(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &[String],
    hints: &CompilePathHints,
) -> Vec<CompiledPath> {
    let Some(exit_phys) = pool.find_node(&exit.exit_node) else {
        return Vec::new();
    };
    let excluded_set: HashSet<&str> = workspace_excluded.iter().map(String::as_str).collect();
    let mut paths = Vec::new();
    let mut seen_path_ids = HashSet::new();

    if !compile_graph_paths(exit, pool, &excluded_set, &mut seen_path_ids, &mut paths) {
        let coupled_next = collect_coupled_next_map(exit, pool);
        collect_manual_paths(exit, pool, &excluded_set, &mut seen_path_ids, &mut paths);

        let has_hard_manual = exit
            .manual_route
            .primary
            .iter()
            .chain(exit.manual_route.backups.iter())
            .any(|s| s.mode != ManualPathMode::FixedSegment);
        let strict_manual_blocks_auto = exit.manual_route.strict_manual_only && has_hard_manual;
        if !strict_manual_blocks_auto {
            collect_auto_paths_with_hints(
                exit,
                exit_phys,
                pool,
                &excluded_set,
                &coupled_next,
                hints,
                &mut seen_path_ids,
                &mut paths,
            );
        }
    }

    if exit.direct_to_exit != DirectToExitPolicy::Off && !has_custom_anchored_routes(exit) {
        push_unique_path(
            &mut paths,
            &mut seen_path_ids,
            build_compiled_path(exit, PathOrigin::Direct, Vec::new()),
        );
    }
    paths
}

pub(crate) fn expand_sources<'a>(
    sources: &[RelaySourceItem],
    global_exclude: &[String],
    max_per_entry: u16,
    exit_node: &NodeRef,
    pool: &'a AssetPool,
) -> Vec<&'a PhysicalNode> {
    expand_sources_filtered(sources, global_exclude, &HashSet::new(), max_per_entry, exit_node, pool)
}

fn collect_manual_paths(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let all_manual = exit
        .manual_route
        .primary
        .iter()
        .map(|spec| (PathOrigin::ManualPrimary, spec))
        .chain(
            exit.manual_route
                .backups
                .iter()
                .map(|spec| (PathOrigin::ManualBackup, spec)),
        );

    for (origin, spec) in all_manual {
        let Some(hops) = resolve_hops(spec, pool) else {
            continue;
        };
        match (spec.mode, hops.as_slice()) {
            (ManualPathMode::FixedEntry, [entry_hop]) => {
                push_unique_path(out, seen, build_compiled_path(exit, origin, vec![entry_hop.clone()]));
                if exit.relay_pool.effective_auto_max_hops() >= 2 {
                    expand_fixed_anchor_2hop(exit, pool, workspace_excluded, origin, entry_hop, true, seen, out);
                }
            }
            (ManualPathMode::FixedExit, [exit_hop]) => {
                push_unique_path(out, seen, build_compiled_path(exit, origin, vec![exit_hop.clone()]));
                if exit.relay_pool.effective_auto_max_hops() >= 2 {
                    expand_fixed_anchor_2hop(exit, pool, workspace_excluded, origin, exit_hop, false, seen, out);
                }
            }
            (ManualPathMode::FixedEnds, [h1, h2]) => {
                push_unique_path(
                    out,
                    seen,
                    build_compiled_path(exit, origin, vec![h1.clone(), h2.clone()]),
                );
            }
            (ManualPathMode::FixedSegment, [h1, h2]) => {
                // Coupled A->B segment competes in auto selection as a macro-node rather than forcing manual lock.
                push_unique_path(
                    out,
                    seen,
                    build_compiled_path(exit, PathOrigin::Auto2Hop, vec![h1.clone(), h2.clone()]),
                );
            }
            _ => {
                push_unique_path(out, seen, build_compiled_path(exit, origin, hops));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn expand_fixed_anchor_2hop(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    origin: PathOrigin,
    anchor: &NodeRef,
    anchor_is_entry: bool,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let rp = &exit.relay_pool;
    let sources = if anchor_is_entry && rp.tier_mode == RelayTierMode::Split2Tier {
        &rp.tier2_sources
    } else {
        &rp.tier1_sources
    };
    let candidates = expand_sources_filtered(
        sources,
        &rp.exclude,
        workspace_excluded,
        rp.max_per_entry,
        &exit.exit_node,
        pool,
    );
    let limit = if rp.tier_mode == RelayTierMode::Split2Tier {
        SPLIT_MAX_2HOP_PATHS
    } else {
        UNIFIED_MAX_2HOP_PATHS
    };
    let mut added = 0usize;
    for peer in candidates {
        if added >= limit {
            return;
        }
        if hop_conflicts_with_node(anchor, peer, exit, pool) {
            continue;
        }
        let hops = if anchor_is_entry {
            vec![anchor.clone(), peer.to_node_ref()]
        } else {
            vec![peer.to_node_ref(), anchor.clone()]
        };
        if push_unique_path(out, seen, build_compiled_path(exit, origin, hops)) {
            added += 1;
        }
    }
}

fn resolve_hops(spec: &ManualPathSpec, pool: &AssetPool) -> Option<Vec<NodeRef>> {
    let mut resolved = Vec::with_capacity(spec.hops.len());
    for hop in &spec.hops {
        let physical = pool.find_node(hop)?;
        resolved.push(physical.to_node_ref());
    }
    Some(resolved)
}

fn collect_coupled_next_map(
    exit: &ChainExitConfig,
    pool: &AssetPool,
) -> HashMap<(String, String), HashSet<(String, String)>> {
    let mut map: HashMap<(String, String), HashSet<(String, String)>> = HashMap::new();
    for spec in exit
        .manual_route
        .primary
        .iter()
        .chain(exit.manual_route.backups.iter())
        .filter(|s| s.mode == ManualPathMode::FixedSegment)
    {
        if let Some([h1, h2]) = resolve_hops(spec, pool).as_deref() {
            map.entry((h1.source_id.clone(), h1.fingerprint.clone()))
                .or_default()
                .insert((h2.source_id.clone(), h2.fingerprint.clone()));
        }
    }
    map
}

pub(crate) fn collect_auto_paths(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    coupled_next: &HashMap<(String, String), HashSet<(String, String)>>,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let Some(exit_phys) = pool.find_node(&exit.exit_node) else {
        return;
    };
    collect_auto_paths_with_hints(
        exit,
        exit_phys,
        pool,
        workspace_excluded,
        coupled_next,
        &CompilePathHints::default(),
        seen,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_auto_paths_with_hints(
    exit: &ChainExitConfig,
    exit_phys: &PhysicalNode,
    pool: &AssetPool,
    workspace_excluded: &HashSet<&str>,
    coupled_next: &HashMap<(String, String), HashSet<(String, String)>>,
    hints: &CompilePathHints,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let RelayPoolConfig {
        tier_mode,
        tier1_sources,
        tier2_sources,
        exclude,
        max_per_entry,
        ..
    } = &exit.relay_pool;
    let effective_auto = exit.relay_pool.effective_auto_max_hops();

    let mut tier1_all = expand_sources_filtered(tier1_sources, exclude, workspace_excluded, 0, &exit.exit_node, pool);
    tier1_all.sort_by_key(|n| crate::pool_slots::is_loopback_host(&n.entry_domain));
    for r1 in &tier1_all {
        let key = (r1.source_id.clone(), r1.fingerprint.clone());
        // If A is coupled to B (A->B), entering A must proceed to B rather than going directly to Exit.
        if coupled_next.contains_key(&key) {
            continue;
        }
        push_unique_path(
            out,
            seen,
            build_compiled_path(exit, PathOrigin::Auto1Hop, vec![r1.to_node_ref()]),
        );
    }

    if effective_auto < 2 {
        return;
    }
    let mut tier1 = expand_sources_filtered(
        tier1_sources,
        exclude,
        workspace_excluded,
        *max_per_entry,
        &exit.exit_node,
        pool,
    );
    tier1.sort_by_key(|n| crate::pool_slots::is_loopback_host(&n.entry_domain));

    match tier_mode {
        RelayTierMode::Unified => {
            let (s1, s2) = select_smart_2hop_pools(&tier1, exit_phys, UNIFIED_MAX_K1, UNIFIED_MAX_K2, hints);
            emit_pruned_2hop(exit, pool, &s1, &s2, coupled_next, UNIFIED_MAX_2HOP_PATHS, seen, out);
            emit_unified_multi_hop(exit, pool, &tier1, &s1, &s2, coupled_next, effective_auto, seen, out);
        }
        RelayTierMode::Split2Tier => {
            let tier2 = expand_sources_filtered(
                tier2_sources,
                exclude,
                workspace_excluded,
                *max_per_entry,
                &exit.exit_node,
                pool,
            );
            emit_pruned_2hop(
                exit,
                pool,
                &tier1,
                &tier2,
                coupled_next,
                SPLIT_MAX_2HOP_PATHS,
                seen,
                out,
            );
        }
    }
}
