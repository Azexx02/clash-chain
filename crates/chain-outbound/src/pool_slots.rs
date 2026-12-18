use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::CompiledPath;
use crate::model::{ChainExitConfig, NodeRef, RelaySourceItem};
use crate::pool_expand::is_excluded;
use std::net::IpAddr;

#[allow(clippy::too_many_arguments)]
pub(crate) fn nodes_conflict_for_chain(
    source_a: &str,
    fp_a: &str,
    name_a: &str,
    domain_a: &str,
    source_b: &str,
    fp_b: &str,
    name_b: &str,
    domain_b: &str,
) -> bool {
    fp_a == fp_b || (source_a == source_b && name_a == name_b) || (!domain_a.is_empty() && domain_a == domain_b)
}

pub(crate) fn hop_conflicts_with_node(
    hop: &NodeRef,
    node: &PhysicalNode,
    exit: &ChainExitConfig,
    pool: &AssetPool,
) -> bool {
    nodes_conflict_for_chain(
        &hop.source_id,
        &hop.fingerprint,
        &hop.display_name,
        &hop.entry_domain,
        &node.source_id,
        &node.fingerprint,
        &node.raw_name,
        &node.entry_domain,
    ) || same_single_package_only(
        &hop.source_id,
        &hop.fingerprint,
        &node.source_id,
        &node.fingerprint,
        exit,
        pool,
    )
}

pub(crate) fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().trim_start_matches('[').trim_end_matches(']');
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    trimmed
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

pub(crate) fn is_loopback_path(path: &CompiledPath) -> bool {
    !path.hops.is_empty() && is_loopback_host(&path.entry_domain)
}

pub(crate) fn same_single_package_only(
    a_source: &str,
    a_fp: &str,
    b_source: &str,
    b_fp: &str,
    exit: &ChainExitConfig,
    pool: &AssetPool,
) -> bool {
    let slots_a = collect_matching_slots(a_source, a_fp, exit, pool);
    let slots_b = collect_matching_slots(b_source, b_fp, exit, pool);
    if slots_a.is_empty() || slots_b.is_empty() {
        return false;
    }
    !slots_a.iter().any(|sa| slots_b.iter().any(|sb| sa != sb))
}

fn collect_matching_slots(
    target_source: &str,
    target_fp: &str,
    exit: &ChainExitConfig,
    pool: &AssetPool,
) -> Vec<usize> {
    let mut slots = Vec::new();
    let iter = exit
        .relay_pool
        .tier1_sources
        .iter()
        .chain(exit.relay_pool.tier2_sources.iter());
    for (idx, src) in iter.enumerate() {
        let matched = match src {
            RelaySourceItem::Node { node } => node.source_id == target_source && node.fingerprint == target_fp,
            RelaySourceItem::Subscription { source_id, exclude, .. } => {
                source_id == target_source
                    && pool
                        .find_by_key(target_source, target_fp)
                        .is_some_and(|phys| !is_excluded(phys, exclude))
            }
            RelaySourceItem::Group {
                source_id,
                group_name,
                exclude,
                ..
            } => {
                source_id == target_source
                    && pool
                        .subscription(source_id)
                        .and_then(|sub| sub.groups.iter().find(|g| g.group_name == *group_name))
                        .is_some_and(|g| g.member_fingerprints.iter().any(|fp| fp == target_fp))
                    && pool
                        .find_by_key(target_source, target_fp)
                        .is_some_and(|phys| !is_excluded(phys, exclude))
            }
            RelaySourceItem::CustomGroup { group_id, exclude, .. } => {
                pool.custom_group_members(group_id)
                    .iter()
                    .any(|m| m.source_id == target_source && m.fingerprint == target_fp)
                    && pool
                        .find_by_key(target_source, target_fp)
                        .is_some_and(|phys| !is_excluded(phys, exclude))
            }
            RelaySourceItem::CustomPackage { nodes, exclude, .. } => {
                nodes
                    .iter()
                    .any(|m| m.source_id == target_source && m.fingerprint == target_fp)
                    && pool
                        .find_by_key(target_source, target_fp)
                        .is_some_and(|phys| !is_excluded(phys, exclude))
            }
        };
        if matched {
            slots.push(idx);
        }
    }
    slots
}
