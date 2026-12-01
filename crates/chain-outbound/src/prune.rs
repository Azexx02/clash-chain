use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::{CompiledPath, build_compiled_path, push_unique_path};
use crate::model::{
    ChainExitConfig, DirectToExitPolicy, ManualPathSpec, NodeRef, RelayPoolConfig, RelaySourceItem, RelayTierMode,
};
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};

const UNIFIED_MAX_K1: usize = 3;
const UNIFIED_MAX_K2: usize = 3;
const UNIFIED_MAX_2HOP_PATHS: usize = 9;
const SPLIT_MAX_2HOP_PATHS: usize = 16;

#[must_use]
pub fn build_exit_paths(exit: &ChainExitConfig, pool: &AssetPool) -> Vec<CompiledPath> {
    if pool.find_node(&exit.exit_node).is_none() {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let mut seen_path_ids = HashSet::new();

    collect_manual_paths(exit, pool, &mut seen_path_ids, &mut paths);

    let strict_manual_blocks_auto = exit.manual_route.strict_manual_only
        && (exit.manual_route.primary.is_some() || !exit.manual_route.backups.is_empty());
    if !strict_manual_blocks_auto {
        collect_auto_paths(exit, pool, &mut seen_path_ids, &mut paths);
    }

    if exit.direct_to_exit != DirectToExitPolicy::Off {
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
    let mut raw_nodes: Vec<&'a PhysicalNode> = Vec::new();
    let mut seen_keys = HashSet::new();

    for source in sources {
        match source {
            RelaySourceItem::Node { node } => {
                if let Some(physical) = pool.find_node(node) {
                    push_physical_candidate(physical, &[], global_exclude, exit_node, &mut seen_keys, &mut raw_nodes);
                }
            }
            RelaySourceItem::Subscription { source_id, exclude, .. } => {
                if let Some(sub) = pool.subscription(source_id) {
                    for physical in &sub.nodes {
                        push_physical_candidate(
                            physical,
                            exclude,
                            global_exclude,
                            exit_node,
                            &mut seen_keys,
                            &mut raw_nodes,
                        );
                    }
                }
            }
            RelaySourceItem::Group {
                source_id,
                group_name,
                exclude,
            } => expand_group_source(
                source_id,
                group_name,
                exclude,
                global_exclude,
                exit_node,
                pool,
                &mut seen_keys,
                &mut raw_nodes,
            ),
        }
    }

    cap_by_entry_domain(raw_nodes, max_per_entry)
}

#[allow(clippy::too_many_arguments)]
fn expand_group_source<'a>(
    source_id: &str,
    group_name: &str,
    exclude: &[String],
    global_exclude: &[String],
    exit_node: &NodeRef,
    pool: &'a AssetPool,
    seen_keys: &mut HashSet<(&'a str, &'a str)>,
    out: &mut Vec<&'a PhysicalNode>,
) {
    let Some(sub) = pool.subscription(source_id) else {
        return;
    };
    let Some(group) = sub.groups.iter().find(|g| g.group_name == *group_name) else {
        return;
    };
    for fp in &group.member_fingerprints {
        if let Some(physical) = pool.find_by_key(source_id, fp) {
            push_physical_candidate(physical, exclude, global_exclude, exit_node, seen_keys, out);
        }
    }
}

fn collect_manual_paths(
    exit: &ChainExitConfig,
    pool: &AssetPool,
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
        push_unique_path(out, seen, build_compiled_path(exit, origin, hops));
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

fn collect_auto_paths(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let RelayPoolConfig {
        tier_mode,
        tier1_sources,
        tier2_sources,
        exclude,
        max_per_entry,
    } = &exit.relay_pool;

    let tier1 = expand_sources(tier1_sources, exclude, *max_per_entry, &exit.exit_node, pool);
    for r1 in &tier1 {
        push_unique_path(
            out,
            seen,
            build_compiled_path(exit, PathOrigin::Auto1Hop, vec![r1.to_node_ref()]),
        );
    }

    match tier_mode {
        RelayTierMode::Unified => {
            let s1 = pick_distinct_entry_candidates(&tier1, UNIFIED_MAX_K1, &HashSet::new());
            let s1_domains: HashSet<&str> = s1.iter().map(|n| n.entry_domain.as_str()).collect();
            let s2 = pick_distinct_entry_candidates(&tier1, UNIFIED_MAX_K2, &s1_domains);
            emit_pruned_2hop(exit, &s1, &s2, UNIFIED_MAX_2HOP_PATHS, seen, out);
        }
        RelayTierMode::Split2Tier => {
            let tier2 = expand_sources(tier2_sources, exclude, *max_per_entry, &exit.exit_node, pool);
            emit_pruned_2hop(exit, &tier1, &tier2, SPLIT_MAX_2HOP_PATHS, seen, out);
        }
    }
}

fn emit_pruned_2hop(
    exit: &ChainExitConfig,
    s1: &[&PhysicalNode],
    s2: &[&PhysicalNode],
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let mut emitted = 0usize;
    for r1 in s1 {
        for r2 in s2 {
            if emitted >= limit {
                return;
            }
            let same_node = r1.source_id == r2.source_id && r1.fingerprint == r2.fingerprint;
            if same_node || r1.entry_domain == r2.entry_domain {
                continue;
            }
            let path = build_compiled_path(exit, PathOrigin::Auto2Hop, vec![r1.to_node_ref(), r2.to_node_ref()]);
            if push_unique_path(out, seen, path) {
                emitted += 1;
            }
        }
    }
}

fn pick_distinct_entry_candidates<'a>(
    candidates: &[&'a PhysicalNode],
    max_count: usize,
    deprioritize_domains: &HashSet<&str>,
) -> Vec<&'a PhysicalNode> {
    let mut picked = Vec::with_capacity(max_count);
    let mut used_domains = HashSet::new();

    for pass_deprioritized in [false, true] {
        for &node in candidates {
            if picked.len() >= max_count {
                return picked;
            }
            let is_deprioritized = deprioritize_domains.contains(node.entry_domain.as_str());
            if is_deprioritized != pass_deprioritized {
                continue;
            }
            if used_domains.insert(node.entry_domain.as_str()) {
                picked.push(node);
            }
        }
    }
    picked
}

fn push_physical_candidate<'a>(
    physical: &'a PhysicalNode,
    item_exclude: &[String],
    global_exclude: &[String],
    exit_node: &NodeRef,
    seen_keys: &mut HashSet<(&'a str, &'a str)>,
    out: &mut Vec<&'a PhysicalNode>,
) {
    let key = (physical.source_id.as_str(), physical.fingerprint.as_str());
    if key == exit_node.identity_key() {
        return;
    }
    if is_excluded(physical, item_exclude) || is_excluded(physical, global_exclude) {
        return;
    }
    if seen_keys.insert(key) {
        out.push(physical);
    }
}

fn cap_by_entry_domain<'a>(nodes: Vec<&'a PhysicalNode>, max_per_entry: u16) -> Vec<&'a PhysicalNode> {
    if max_per_entry == 0 {
        return nodes;
    }
    let limit = usize::from(max_per_entry);
    let mut counts: HashMap<&'a str, usize> = HashMap::new();
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let count = counts.entry(node.entry_domain.as_str()).or_insert(0);
        if *count < limit {
            *count += 1;
            out.push(node);
        }
    }
    out
}

fn is_excluded(physical: &PhysicalNode, patterns: &[String]) -> bool {
    let lower = physical.display_name.to_ascii_lowercase();
    patterns.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).any(|pat| {
        if let Some(fp) = pat.strip_prefix("fp:") {
            physical.fingerprint == fp
        } else {
            lower.contains(&pat.to_ascii_lowercase())
        }
    })
}
