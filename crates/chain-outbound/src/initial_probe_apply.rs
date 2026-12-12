use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::history_filter::verify_baseline_ip_match;
use crate::pool_slots::is_loopback_path;
use crate::state_sync::ProbeCandidate;
use std::collections::HashSet;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub(crate) async fn verify_winner_ip(
        &self,
        exit_id: &str,
        obj_name: &str,
        ip_echo_url: &str,
        baseline: &str,
    ) -> Option<Result<String, String>> {
        if let Some(cached) = self.cached_verified_ip(exit_id, obj_name).await {
            return Some(if cached == baseline { Ok(cached) } else { Err(cached) });
        }
        let res = verify_baseline_ip_match(self.gateway.as_ref(), obj_name, ip_echo_url, baseline).await;
        if let Some(Ok(ip)) = &res {
            self.cache_verified_ip(exit_id, obj_name, ip).await;
        }
        res
    }
}

pub(crate) fn collect_phase_b_candidates(
    paths: &[CompiledPath],
    tier_indices: &[usize],
    failed_first_hops: &HashSet<(String, String)>,
) -> Vec<ProbeCandidate> {
    let two_hop: Vec<usize> = tier_indices
        .iter()
        .copied()
        .filter(|&idx| {
            paths.get(idx).is_some_and(|p| {
                p.hops.len() >= 2
                    && p.hops
                        .first()
                        .is_none_or(|h| !failed_first_hops.contains(&(h.source_id.clone(), h.fingerprint.clone())))
            })
        })
        .collect();
    let has_non_loopback = two_hop
        .iter()
        .any(|&idx| paths.get(idx).is_some_and(|p| !is_loopback_path(p)));
    two_hop
        .into_iter()
        .filter_map(|idx| {
            let path = paths.get(idx)?;
            if has_non_loopback && is_loopback_path(path) {
                return None;
            }
            Some(ProbeCandidate {
                idx,
                obj_name: path.obj_name.clone(),
                hops_len: path.hops.len(),
                first_hop: None,
            })
        })
        .collect()
}
