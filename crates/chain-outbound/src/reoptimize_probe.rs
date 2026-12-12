use crate::cluster::{PathClusterKey, path_cluster_key};
use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::telemetry::PathOrigin;
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet};
use tokio_util::sync::CancellationToken;

const REOPT_CONCURRENCY: usize = 20;
const REOPT_TIMEOUT_MS: u32 = 1_800;
const REOPT_CLUSTER_SCOUT_THRESHOLD: usize = 12;
const REOPT_TOP_CLUSTERS: usize = 3;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub(crate) async fn probe_reopt_clustered(
        &self,
        candidates: &[(usize, CompiledPath)],
        current_idx: usize,
        target_url: &str,
        cancel: &CancellationToken,
    ) -> Option<HashMap<usize, u32>> {
        if candidates.len() <= REOPT_CLUSTER_SCOUT_THRESHOLD {
            return self.probe_reopt_batch(candidates, target_url, cancel).await;
        }

        let mut groups: HashMap<PathClusterKey, Vec<(usize, CompiledPath)>> = HashMap::new();
        let mut order = Vec::new();
        let mut must_expand_clusters = HashSet::new();
        for (idx, path) in candidates {
            let key = path_cluster_key(path);
            if *idx == current_idx || path.origin == PathOrigin::ManualBackup {
                must_expand_clusters.insert(key.clone());
            }
            if !groups.contains_key(&key) {
                order.push(key.clone());
            }
            groups.entry(key).or_default().push((*idx, path.clone()));
        }

        let scouts: Vec<(usize, CompiledPath)> = order
            .iter()
            .filter_map(|k| groups.get_mut(k).and_then(|v| (!v.is_empty()).then(|| v.remove(0))))
            .collect();
        let mut out = self.probe_reopt_batch(&scouts, target_url, cancel).await?;

        let mut alive: Vec<(u32, PathClusterKey)> = Vec::new();
        for key in &order {
            if let Some(best_rtt) = scouts
                .iter()
                .filter(|(_, p)| path_cluster_key(p) == *key)
                .filter_map(|(idx, _)| out.get(idx).copied())
                .min()
            {
                alive.push((best_rtt, key.clone()));
            }
        }
        alive.sort_by_key(|(rtt, _)| *rtt);
        let mut expand_keys: HashSet<PathClusterKey> =
            alive.into_iter().take(REOPT_TOP_CLUSTERS).map(|(_, k)| k).collect();
        expand_keys.extend(must_expand_clusters);

        let rest: Vec<(usize, CompiledPath)> = expand_keys
            .into_iter()
            .flat_map(|k| groups.remove(&k).unwrap_or_default())
            .collect();
        if !rest.is_empty() {
            let more = self.probe_reopt_batch(&rest, target_url, cancel).await?;
            out.extend(more);
        }
        Some(out)
    }

    async fn probe_reopt_batch(
        &self,
        candidates: &[(usize, CompiledPath)],
        target_url: &str,
        cancel: &CancellationToken,
    ) -> Option<HashMap<usize, u32>> {
        let fut = stream::iter(candidates.iter().cloned())
            .map(|(idx, path)| async move {
                let rtt = self
                    .gateway
                    .delay_proxy(&path.obj_name, target_url, REOPT_TIMEOUT_MS)
                    .await
                    .ok();
                (idx, rtt)
            })
            .buffer_unordered(REOPT_CONCURRENCY)
            .collect::<Vec<(usize, Option<u32>)>>();

        let results = tokio::select! {
            biased;
            () = cancel.cancelled() => return None,
            list = fut => list,
        };
        Some(
            results
                .into_iter()
                .filter_map(|(idx, rtt)| rtt.map(|v| (idx, v)))
                .collect(),
        )
    }
}
