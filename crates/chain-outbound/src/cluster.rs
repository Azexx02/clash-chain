use crate::asset::PhysicalNode;
use crate::dag::CompiledPath;
use crate::pool_slots::is_loopback_host;
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Default)]
pub struct CompilePathHints {
    pub relay_ingress_rtt_ms: HashMap<(String, String), u32>,
    pub exit_relay_priors: HashMap<(String, String, String), (u32, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegionBucket {
    Hk,
    Tw,
    Jp,
    Sg,
    Kr,
    Us,
    Uk,
    De,
    Other,
}

#[must_use]
pub fn infer_region_bucket(name: &str) -> RegionBucket {
    let lower = name.to_ascii_lowercase();
    if contains_any(&lower, &["hk", "hong kong", "hongkong", "香港", "港"]) {
        return RegionBucket::Hk;
    }
    if contains_any(&lower, &["tw", "taiwan", "taipei", "台湾", "台北", "台"]) {
        return RegionBucket::Tw;
    }
    if contains_any(&lower, &["jp", "japan", "tokyo", "osaka", "日本", "东京", "大阪"]) {
        return RegionBucket::Jp;
    }
    if contains_any(&lower, &["sg", "singapore", "新加坡", "狮城"]) {
        return RegionBucket::Sg;
    }
    if contains_any(&lower, &["kr", "korea", "seoul", "韩国", "首尔"]) {
        return RegionBucket::Kr;
    }
    if contains_any(
        &lower,
        &[
            "us",
            "usa",
            "united states",
            "los angeles",
            "silicon valley",
            "new york",
            "seattle",
            "san jose",
            "美国",
            "洛杉矶",
            "硅谷",
            "纽约",
            "西雅图",
        ],
    ) {
        return RegionBucket::Us;
    }
    if contains_any(&lower, &["uk", "britain", "london", "英国", "伦敦"]) {
        return RegionBucket::Uk;
    }
    if contains_any(&lower, &["de", "germany", "frankfurt", "德国", "法兰克福"]) {
        return RegionBucket::De;
    }
    RegionBucket::Other
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

const fn is_near_asia(region: RegionBucket) -> bool {
    matches!(
        region,
        RegionBucket::Hk | RegionBucket::Tw | RegionBucket::Jp | RegionBucket::Sg | RegionBucket::Kr
    )
}

#[must_use]
pub fn ingress_group(entry_domain: &str) -> String {
    let trimmed = entry_domain.trim().to_ascii_lowercase();
    if let Ok(ip) = trimmed.parse::<Ipv4Addr>() {
        let [a, b, c, _] = ip.octets();
        return format!("{a}.{b}.{c}.0/24");
    }
    trimmed
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathClusterKey {
    Direct,
    OneHop {
        source_id: String,
        ingress: String,
        region: RegionBucket,
    },
    TwoHop {
        hop1_source: String,
        hop1_ingress: String,
        hop1_region: RegionBucket,
        hop2_region: RegionBucket,
    },
}

pub(crate) fn path_cluster_key(path: &CompiledPath) -> PathClusterKey {
    match path.hops.as_slice() {
        [] => PathClusterKey::Direct,
        [h1] => PathClusterKey::OneHop {
            source_id: h1.source_id.clone(),
            ingress: ingress_group(&h1.entry_domain),
            region: infer_region_bucket(&h1.display_name),
        },
        [h1, .., h_last] => PathClusterKey::TwoHop {
            hop1_source: h1.source_id.clone(),
            hop1_ingress: ingress_group(&h1.entry_domain),
            hop1_region: infer_region_bucket(&h1.display_name),
            hop2_region: infer_region_bucket(&h_last.display_name),
        },
    }
}

/// Selects near-ingress S1 and exit-adjacent S2 pools using measured hop latencies or region affinity.
pub(crate) fn select_smart_2hop_pools<'a>(
    candidates: &[&'a PhysicalNode],
    exit_phys: &PhysicalNode,
    k1: usize,
    k2: usize,
    hints: &CompilePathHints,
) -> (Vec<&'a PhysicalNode>, Vec<&'a PhysicalNode>) {
    let mut ranked_s1: Vec<(usize, &'a PhysicalNode)> = candidates.iter().copied().enumerate().collect();
    ranked_s1.sort_by_key(|(idx, node)| {
        let loopback = is_loopback_host(&node.entry_domain);
        let key = (node.source_id.clone(), node.fingerprint.clone());
        let known_ingress = hints.relay_ingress_rtt_ms.get(&key).copied().unwrap_or(u32::MAX);
        let region_rank = u8::from(!is_near_asia(infer_region_bucket(&node.display_name)));
        (loopback, known_ingress, region_rank, *idx)
    });
    let s1 = pick_distinct_from_sorted(&ranked_s1, k1, &HashSet::new());
    let s1_domains: HashSet<&str> = s1.iter().map(|n| n.entry_domain.as_str()).collect();
    let s1_regions: HashSet<RegionBucket> = s1.iter().map(|n| infer_region_bucket(&n.display_name)).collect();
    let exit_region = infer_region_bucket(&exit_phys.display_name);

    let mut ranked_s2: Vec<(usize, &'a PhysicalNode)> = candidates.iter().copied().enumerate().collect();
    ranked_s2.sort_by(|(idx_a, a), (idx_b, b)| {
        let ka = s2_sort_key(a, exit_phys, exit_region, &s1_regions, hints);
        let kb = s2_sort_key(b, exit_phys, exit_region, &s1_regions, hints);
        ka.0.cmp(&kb.0)
            .then_with(|| ka.1.cmp(&kb.1))
            .then_with(|| ka.2.cmp(&kb.2))
            .then_with(|| ka.3.cmp(&kb.3))
            .then_with(|| kb.4.total_cmp(&ka.4))
            .then_with(|| idx_a.cmp(idx_b))
    });
    let s2 = pick_distinct_from_sorted(&ranked_s2, k2, &s1_domains);
    (s1, s2)
}

fn s2_sort_key(
    node: &PhysicalNode,
    exit_phys: &PhysicalNode,
    exit_region: RegionBucket,
    s1_regions: &HashSet<RegionBucket>,
    hints: &CompilePathHints,
) -> (bool, u32, u8, u8, f64) {
    let loopback = is_loopback_host(&node.entry_domain);
    let node_key = (node.source_id.clone(), node.fingerprint.clone());
    let prior_key = (
        exit_phys.fingerprint.clone(),
        node.source_id.clone(),
        node.fingerprint.clone(),
    );
    let estimated_last_mile = match (
        hints.relay_ingress_rtt_ms.get(&node_key),
        hints.exit_relay_priors.get(&prior_key),
    ) {
        (Some(&ingress), Some(&(one_hop, _))) => one_hop.saturating_sub(ingress).max(1),
        _ => u32::MAX,
    };
    let node_region = infer_region_bucket(&node.display_name);
    let region_mismatch = u8::from(exit_region == RegionBucket::Other || node_region != exit_region);
    let same_s1_region = u8::from(node_region != RegionBucket::Other && s1_regions.contains(&node_region));
    let prior_util = hints.exit_relay_priors.get(&prior_key).map_or(0.0, |&(_, u)| u);
    (
        loopback,
        estimated_last_mile,
        region_mismatch,
        same_s1_region,
        prior_util,
    )
}

fn pick_distinct_from_sorted<'a>(
    sorted: &[(usize, &'a PhysicalNode)],
    max_count: usize,
    deprioritize_domains: &HashSet<&str>,
) -> Vec<&'a PhysicalNode> {
    let mut picked = Vec::with_capacity(max_count);
    let mut used_domains = HashSet::new();
    for pass_deprioritized in [false, true] {
        for &(_, node) in sorted {
            if picked.len() >= max_count {
                return picked;
            }
            if deprioritize_domains.contains(node.entry_domain.as_str()) != pass_deprioritized {
                continue;
            }
            if used_domains.insert(node.entry_domain.as_str()) {
                picked.push(node);
            }
        }
    }
    picked
}
