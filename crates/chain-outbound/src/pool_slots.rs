use crate::asset::AssetPool;
use crate::dag::CompiledPath;
use crate::model::{ChainExitConfig, RelaySourceItem};
use crate::pool_expand::is_excluded;
use std::net::IpAddr;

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
    if a_source != b_source {
        return false;
    }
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
        };
        if matched {
            slots.push(idx);
        }
    }
    slots
}
