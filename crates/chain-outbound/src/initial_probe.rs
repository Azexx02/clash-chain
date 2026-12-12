use crate::cluster::{PathClusterKey, path_cluster_key};
use crate::cluster_probe::{drain_top_alive_clusters, partition_by_cluster, take_scout_wave, take_second_scouts};
use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::initial_probe_apply::collect_phase_b_candidates;
use crate::state_sync::{ProbeCandidate, collect_initial_probe_tiers, collect_phase_a_candidates};
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_manual_degraded, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason};
use futures::stream::{self, StreamExt as _};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;

const INITIAL_PROBE_CONCURRENCY: usize = 24;
const INITIAL_PROBE_TIMEOUT_MS: u32 = 2_000;
const TWO_HOP_PENALTY_MS: u32 = 15;
const CLUSTER_SCOUT_THRESHOLD: usize = 12;
const TOP_ALIVE_CLUSTERS: usize = 3;

struct InitialProbeCtx<'a> {
    exit_id: &'a str,
    lock: &'a Arc<Mutex<ExitGuardState>>,
    sem: &'a Arc<Semaphore>,
    target_url: &'a str,
    ip_echo_url: &'a str,
    is_active: bool,
    cancel: &'a CancellationToken,
}

const fn is_hard_frozen(state: &ExitRuntimeState) -> bool {
    matches!(
        state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. } | FreezeReason::ExitNodeMissing
        }
    )
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn probe_board_exits_initial(&self, cancel: CancellationToken) {
        let probe = self.probe.read().await.clone();
        if !probe.enabled {
            return;
        }
        let target_url = probe
            .targets
            .first()
            .cloned()
            .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());

        let active_exit_ids = self.active_exit_ids.read().await.clone();
        let exit_entries: Vec<(String, Arc<Mutex<ExitGuardState>>)> = self
            .exits
            .read()
            .await
            .iter()
            .map(|(id, lock)| (id.clone(), Arc::clone(lock)))
            .collect();
        if exit_entries.is_empty() {
            return;
        }

        let sem = Arc::new(Semaphore::new(INITIAL_PROBE_CONCURRENCY));
        let fut = stream::iter(exit_entries)
            .map(|(exit_id, lock)| {
                let active = active_exit_ids.contains(&exit_id);
                let (s, t_url, ip_url, tok) = (
                    Arc::clone(&sem),
                    target_url.clone(),
                    probe.ip_echo_url.clone(),
                    cancel.clone(),
                );
                async move {
                    let ctx = InitialProbeCtx {
                        exit_id: &exit_id,
                        lock: &lock,
                        sem: &s,
                        target_url: &t_url,
                        ip_echo_url: &ip_url,
                        is_active: active,
                        cancel: &tok,
                    };
                    self.probe_single_exit_initial(&ctx).await;
                }
            })
            .buffer_unordered(8)
            .collect::<Vec<()>>();
        tokio::select! {
            biased;
            () = cancel.cancelled() => {}
            _ = fut => {}
        }
    }

    async fn probe_single_exit_initial(&self, ctx: &InitialProbeCtx<'_>) {
        let info = {
            let state = ctx.lock.lock().await;
            let frozen = matches!(
                state.telemetry.state,
                ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift { .. } | FreezeReason::ExitNodeMissing
                }
            );
            if !state.info.healthy || state.info.paused || state.info.paths.is_empty() || frozen {
                return;
            }
            state.info.clone()
        };

        for tier_indices in collect_initial_probe_tiers(&info.paths, info.strict_manual_only) {
            let mut best: Option<(usize, u32, u32)> = None;
            let mut failed_first_hops = HashSet::new();

            let phase_a = collect_phase_a_candidates(&info.paths, &tier_indices);
            if !phase_a.is_empty()
                && !self
                    .run_clustered_phase(ctx, &info.paths, phase_a, &mut best, Some(&mut failed_first_hops))
                    .await
            {
                return;
            }

            let phase_b = collect_phase_b_candidates(&info.paths, &tier_indices, &failed_first_hops);
            if !phase_b.is_empty()
                && !self
                    .run_clustered_phase(ctx, &info.paths, phase_b, &mut best, None)
                    .await
            {
                return;
            }

            if let Some((win_idx, _, win_rtt)) = best {
                self.apply_initial_winner(ctx, win_idx, win_rtt).await;
                return;
            }
        }
    }

    async fn run_clustered_phase(
        &self,
        ctx: &InitialProbeCtx<'_>,
        paths: &[CompiledPath],
        candidates: Vec<ProbeCandidate>,
        best: &mut Option<(usize, u32, u32)>,
        mut failed_first_hops: Option<&mut HashSet<(String, String)>>,
    ) -> bool {
        if candidates.len() <= CLUSTER_SCOUT_THRESHOLD {
            return self
                .run_probe_batch(ctx, candidates, best, failed_first_hops, true)
                .await
                .is_some();
        }

        let mut parts = partition_by_cluster(candidates, paths, |c| c.idx);
        let (scouts, deferred_keys) = take_scout_wave(&mut parts, 2, 1);
        let Some(scout_res) = self
            .run_probe_batch(ctx, scouts, best, failed_first_hops.as_deref_mut(), true)
            .await
        else {
            return false;
        };

        let mut alive_keys = HashSet::new();
        let mut alive_rtts: Vec<(u32, PathClusterKey)> = Vec::new();
        for (idx, maybe_rtt) in scout_res {
            if let Some(rtt) = maybe_rtt
                && let Some(path) = paths.get(idx)
            {
                let key = path_cluster_key(path);
                alive_keys.insert(key.clone());
                alive_rtts.push((rtt, key));
            }
        }

        let second_scouts = take_second_scouts(&mut parts, &deferred_keys, &alive_keys);
        if !second_scouts.is_empty() {
            let Some(second_res) = self
                .run_probe_batch(ctx, second_scouts, best, failed_first_hops.as_deref_mut(), false)
                .await
            else {
                return false;
            };
            for (idx, maybe_rtt) in second_res {
                let Some(rtt) = maybe_rtt else { continue };
                let Some(path) = paths.get(idx) else { continue };
                let key = path_cluster_key(path);
                if alive_keys.insert(key.clone()) {
                    alive_rtts.push((rtt, key));
                }
            }
        }

        let (expand, _) = drain_top_alive_clusters(&mut parts, alive_rtts, Some(TOP_ALIVE_CLUSTERS));
        if expand.is_empty() {
            return true;
        }
        self.run_probe_batch(ctx, expand, best, failed_first_hops, false)
            .await
            .is_some()
    }

    async fn run_probe_batch(
        &self,
        ctx: &InitialProbeCtx<'_>,
        candidates: Vec<ProbeCandidate>,
        best: &mut Option<(usize, u32, u32)>,
        mut failed_first_hops: Option<&mut HashSet<(String, String)>>,
        apply_first_fast: bool,
    ) -> Option<Vec<(usize, Option<u32>)>> {
        let mut s = stream::iter(candidates)
            .map(|cand| {
                let permit_sem = Arc::clone(ctx.sem);
                async move {
                    let Ok(_permit) = permit_sem.acquire_owned().await else {
                        return (cand.idx, cand.obj_name, cand.hops_len, cand.first_hop, None);
                    };
                    let rtt = self
                        .gateway
                        .delay_proxy(&cand.obj_name, ctx.target_url, INITIAL_PROBE_TIMEOUT_MS)
                        .await
                        .ok();
                    (cand.idx, cand.obj_name, cand.hops_len, cand.first_hop, rtt)
                }
            })
            .buffer_unordered(INITIAL_PROBE_CONCURRENCY);

        let mut applied_first = !apply_first_fast;
        let mut results = Vec::new();
        loop {
            let next = tokio::select! {
                biased;
                () = ctx.cancel.cancelled() => return None,
                item = s.next() => item,
            };
            let Some((idx, obj_name, hops_len, first_hop, maybe_rtt)) = next else {
                break;
            };
            results.push((idx, maybe_rtt));
            let Some(rtt) = maybe_rtt else {
                if hops_len == 1
                    && let Some(key) = first_hop
                    && let Some(ref mut set_ref) = failed_first_hops
                {
                    set_ref.insert(key);
                }
                continue;
            };
            self.cache_recent_rtt(ctx.exit_id, &obj_name, rtt).await;
            let score = if hops_len >= 2 {
                rtt.saturating_add(TWO_HOP_PENALTY_MS)
            } else {
                rtt
            };
            if best.is_none_or(|(b_idx, b_score, _)| (score, idx) < (b_score, b_idx)) {
                *best = Some((idx, score, rtt));
                if !applied_first {
                    applied_first = true;
                    self.apply_initial_winner(ctx, idx, rtt).await;
                }
            }
        }
        Some(results)
    }

    async fn apply_initial_winner(&self, ctx: &InitialProbeCtx<'_>, winner_idx: usize, winner_rtt: u32) {
        let (winner_path, maybe_baseline) = {
            let state = ctx.lock.lock().await;
            let Some(p) = state.info.paths.get(winner_idx).cloned() else {
                return;
            };
            if is_hard_frozen(&state.telemetry.state) {
                return;
            }
            (p, state.telemetry.baseline_exit_ip.clone())
        };
        let mut verified_ip = None;
        if let Some(baseline) = maybe_baseline {
            match self
                .verify_winner_ip(ctx.exit_id, &winner_path.obj_name, ctx.ip_echo_url, &baseline)
                .await
            {
                None => return,
                Some(Ok(ip)) => verified_ip = Some(ip),
                Some(Err(observed)) => {
                    self.invalidate_exit_ip_cache(ctx.exit_id).await;
                    let mut state = ctx.lock.lock().await;
                    state.telemetry.observed_exit_ip = Some(observed.clone());
                    state.telemetry.state = ExitRuntimeState::Frozen {
                        reason: FreezeReason::IpDrift {
                            baseline_ip: baseline,
                            observed_ip: observed,
                        },
                    };
                    state.telemetry.message = Some("Detected exit IP drift during initial probe; frozen".to_owned());
                    drop(state);
                    self.bump_revision();
                    return;
                }
            }
        }

        let now = self.clock.now_unix_secs();
        let selector_and_obj = {
            let mut state = ctx.lock.lock().await;
            let Some(current) = state.info.paths.get(winner_idx).cloned() else {
                return;
            };
            if current.path_id != winner_path.path_id || is_hard_frozen(&state.telemetry.state) {
                return;
            }
            state.active_path_idx = winner_idx;
            state.path_breakers.remove(&current.path_id);
            state.entry_breakers.remove(&current.entry_domain);
            state.telemetry.consecutive_failures = 0;
            state.telemetry.message = None;
            state.telemetry.broken_paths = state
                .path_breakers
                .iter()
                .filter(|(_, b)| b.until_ts > now)
                .map(|(id, _)| id.clone())
                .collect();
            apply_active_path_meta(&mut state.telemetry, &current);
            state.telemetry.last_rtt_ms = Some(winner_rtt);
            state.telemetry.last_check_ts = Some(now);
            if let Some(ip) = verified_ip {
                state.telemetry.observed_exit_ip = Some(ip);
            }
            state.telemetry.state = if ctx.is_active {
                running_state(&current, is_manual_degraded(&state.info.paths, &current))
            } else {
                ExitRuntimeState::Dormant
            };
            (state.info.selector_group.clone(), current.obj_name)
        };
        let _ = self
            .gateway
            .select_group_proxy(&selector_and_obj.0, &selector_and_obj.1)
            .await;
        self.bump_revision();
    }
}
