use crate::cluster::{PathClusterKey, path_cluster_key};
use crate::dag::CompiledPath;
use std::collections::{HashMap, HashSet};

pub(crate) struct ClusterPartitions<T> {
    pub(crate) order: Vec<PathClusterKey>,
    pub(crate) buckets: HashMap<PathClusterKey, Vec<T>>,
}

/// Partition items by their path cluster key while preserving original order.
pub(crate) fn partition_by_cluster<T>(
    items: Vec<T>,
    paths: &[CompiledPath],
    get_idx: impl Fn(&T) -> usize,
) -> ClusterPartitions<T> {
    let mut buckets: HashMap<PathClusterKey, Vec<T>> = HashMap::new();
    let mut order = Vec::new();
    for item in items {
        let key = paths
            .get(get_idx(&item))
            .map_or(PathClusterKey::Direct, path_cluster_key);
        if !buckets.contains_key(&key) {
            order.push(key.clone());
        }
        buckets.entry(key).or_default().push(item);
    }
    ClusterPartitions { order, buckets }
}

/// Take up to `scouts_per_cluster` scout items from clusters with >= `min_cluster_len`,
/// taking all items from smaller clusters directly into the first wave.
pub(crate) fn take_scout_wave<T>(
    parts: &mut ClusterPartitions<T>,
    min_cluster_len: usize,
    scouts_per_cluster: usize,
) -> (Vec<T>, Vec<PathClusterKey>) {
    let mut wave1 = Vec::new();
    let mut deferred_keys = Vec::new();
    for key in &parts.order {
        let Some(bucket) = parts.buckets.get_mut(key) else {
            continue;
        };
        if bucket.len() < min_cluster_len {
            wave1.append(bucket);
        } else {
            let take_n = scouts_per_cluster.min(bucket.len());
            wave1.extend(bucket.drain(..take_n));
            if !bucket.is_empty() {
                deferred_keys.push(key.clone());
            }
        }
    }
    (wave1, deferred_keys)
}

/// Pop one fallback scout from each cluster that had no reachable scout in `alive_keys`.
pub(crate) fn take_second_scouts<T>(
    parts: &mut ClusterPartitions<T>,
    deferred_keys: &[PathClusterKey],
    alive_keys: &HashSet<PathClusterKey>,
) -> Vec<T> {
    let mut second = Vec::new();
    for key in deferred_keys {
        if alive_keys.contains(key) {
            continue;
        }
        if let Some(bucket) = parts.buckets.get_mut(key)
            && !bucket.is_empty()
        {
            second.push(bucket.remove(0));
        }
    }
    second
}

/// Rank alive clusters by best scout RTT and drain remaining items for the top `max_clusters`.
pub(crate) fn drain_top_alive_clusters<T>(
    parts: &mut ClusterPartitions<T>,
    mut alive_rtts: Vec<(u32, PathClusterKey)>,
    max_clusters: Option<usize>,
) -> (Vec<T>, Vec<T>) {
    alive_rtts.sort_by_key(|(rtt, _)| *rtt);
    let mut keep_keys = HashSet::new();
    for (_, key) in alive_rtts.into_iter().take(max_clusters.unwrap_or(usize::MAX)) {
        keep_keys.insert(key);
    }

    let mut expand = Vec::new();
    let mut skipped = Vec::new();
    for key in &parts.order {
        if let Some(mut bucket) = parts.buckets.remove(key) {
            if keep_keys.contains(key) {
                expand.append(&mut bucket);
            } else {
                skipped.append(&mut bucket);
            }
        }
    }
    (expand, skipped)
}
