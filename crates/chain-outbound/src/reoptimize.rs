use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::pool_slots::is_loopback_path;
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_manual_degraded, is_path_broken, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason, PathOrigin};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

const REOPT_CONCURRENCY: usize = 16;
const REOPT_TIMEOUT_MS: u32 = 2_000;
const REOPT_TWO_HOP_PENALTY_MS: u32 = 15;
const REOPT_MIN_GAIN_MS: u32 = 20;
const REOPT_MIN_IMPROVE_PCT: u32 = 20;
const REOPT_COOLDOWN_SECS: u64 = 900;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn reoptimize_exit_rtt(&self, exit_id: &str, cancel: &CancellationToken) -> Result<bool, ChainError> {
        let probe = self.probe.read().await.clone();
        let is_active = self.active_exit_ids.read().await.contains(exit_id);
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return Ok(false);
        };
        if !probe.enabled || !is_active {
            return Ok(false);
        }

        let now = self.clock.now_unix_secs();
        let prep = {
            let state = lock.lock().await;
            prepare_reopt_candidates(&state, now)
        };
        let Some((selector_group, baseline_ip, current_idx, active_path, candidates)) = prep else {
            return Ok(false);
        };

        let target_url = probe
            .targets
            .first()
            .cloned()
            .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());
        let Some(rtt_map) = probe_candidates(Arc::clone(&self.gateway), &candidates, &target_url, cancel).await else {
            return Ok(false);
        };

        let current_score = rtt_map
            .get(&current_idx)
            .map(|&rtt| scored_rtt(rtt, active_path.hops.len()));
        let upgrading_from_auto = matches!(
            active_path.origin,
            PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct
        );
        let has_manual_backup_rtt = candidates
            .iter()
            .any(|(idx, p)| p.origin == PathOrigin::ManualBackup && rtt_map.contains_key(idx));
        let best = candidates
            .iter()
            .filter(|(idx, _)| !(upgrading_from_auto && has_manual_backup_rtt && *idx == current_idx))
            .filter_map(|(idx, path)| {
                let &rtt = rtt_map.get(idx)?;
                Some((*idx, path, scored_rtt(rtt, path.hops.len()), rtt))
            })
            .min_by_key(|(idx, _, score, _)| (*score, *idx));

        let Some((winner_idx, winner_path, winner_score, _winner_rtt)) = best else {
            return Ok(false);
        };
        if !qualifies_rtt_switch(
            winner_idx,
            winner_score,
            winner_path.origin,
            current_idx,
            current_score,
            active_path.origin,
        ) {
            if let Some(&cur_rtt) = rtt_map.get(&current_idx) {
                let mut state = lock.lock().await;
                if state
                    .info
                    .paths
                    .get(current_idx)
                    .is_some_and(|p| p.path_id == active_path.path_id)
                {
                    state.telemetry.last_rtt_ms = Some(cur_rtt);
                    state.telemetry.last_check_ts = Some(now);
                    drop(state);
                    self.bump_revision();
                }
            }
            return Ok(false);
        }

        let Ok(confirmed_rtt) = self
            .gateway
            .delay_proxy(&winner_path.obj_name, &target_url, REOPT_TIMEOUT_MS)
            .await
        else {
            return Ok(false);
        };
        let confirmed_score = scored_rtt(confirmed_rtt, winner_path.hops.len());
        if !qualifies_rtt_switch(
            winner_idx,
            confirmed_score,
            winner_path.origin,
            current_idx,
            current_score,
            active_path.origin,
        ) {
            return Ok(false);
        }

        if let Some(baseline) = baseline_ip {
            let Ok(observed) = self
                .gateway
                .fetch_exit_ip(&winner_path.obj_name, &probe.ip_echo_url)
                .await
            else {
                return Ok(false);
            };
            let mut state = lock.lock().await;
            state.telemetry.observed_exit_ip = Some(observed.clone());
            if observed != baseline {
                state.telemetry.state = ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift {
                        baseline_ip: baseline,
                        observed_ip: observed,
                    },
                };
                state.telemetry.message = Some("Detected exit IP drift before RTT re-optimization; frozen".to_owned());
                drop(state);
                self.bump_revision();
                return Ok(false);
            }
        }

        self.gateway
            .select_group_proxy(&selector_group, &winner_path.obj_name)
            .await?;

        let applied = {
            let mut state = lock.lock().await;
            let still_valid = state
                .info
                .paths
                .get(winner_idx)
                .is_some_and(|p| p.path_id == winner_path.path_id);
            let frozen = matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. });
            if still_valid && !frozen {
                state.active_path_idx = winner_idx;
                apply_active_path_meta(&mut state.telemetry, winner_path);
                state.telemetry.last_rtt_ms = Some(confirmed_rtt);
                state.telemetry.last_check_ts = Some(now);
                state.telemetry.state = running_state(winner_path, is_manual_degraded(&state.info.paths, winner_path));
                state.telemetry.message = Some(format!("Switched to lower-latency path ({confirmed_rtt} ms)"));
                state.ranker.cooldown_until_ts = now.saturating_add(REOPT_COOLDOWN_SECS);
                true
            } else {
                false
            }
        };
        if applied {
            self.bump_revision();
        }
        Ok(applied)
    }
}

type ReoptPrep = (String, Option<String>, usize, CompiledPath, Vec<(usize, CompiledPath)>);

fn prepare_reopt_candidates(state: &ExitGuardState, now: u64) -> Option<ReoptPrep> {
    if !state.info.healthy
        || state.info.paused
        || state.info.paths.is_empty()
        || matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. })
    {
        return None;
    }
    let active = state.active_path()?.clone();
    if active.origin == PathOrigin::ManualPrimary || now < state.ranker.cooldown_until_ts {
        return None;
    }
    let current_idx = state.active_path_idx;
    let has_healthy_manual_backup = state
        .info
        .paths
        .iter()
        .any(|p| p.origin == PathOrigin::ManualBackup && !is_path_broken(state, p, now));
    let manual_backup_tier = active.origin == PathOrigin::ManualBackup || has_healthy_manual_backup;

    let raw: Vec<(usize, CompiledPath)> = state
        .info
        .paths
        .iter()
        .enumerate()
        .filter(|(idx, p)| {
            let in_tier = if manual_backup_tier {
                p.origin == PathOrigin::ManualBackup
            } else {
                matches!(
                    p.origin,
                    PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct
                )
            };
            *idx == current_idx || (in_tier && !is_path_broken(state, p, now))
        })
        .map(|(idx, p)| (idx, p.clone()))
        .collect();

    let has_real = raw.iter().any(|(_, p)| !is_loopback_path(p));
    let candidates: Vec<(usize, CompiledPath)> = raw
        .into_iter()
        .filter(|(idx, p)| *idx == current_idx || !has_real || !is_loopback_path(p))
        .collect();
    if candidates.is_empty() {
        return None;
    }
    Some((
        state.info.selector_group.clone(),
        state.telemetry.baseline_exit_ip.clone(),
        current_idx,
        active,
        candidates,
    ))
}

const fn scored_rtt(rtt: u32, hops_len: usize) -> u32 {
    if hops_len >= 2 {
        rtt.saturating_add(REOPT_TWO_HOP_PENALTY_MS)
    } else {
        rtt
    }
}

fn qualifies_rtt_switch(
    best_idx: usize,
    best_score: u32,
    best_origin: PathOrigin,
    current_idx: usize,
    current_score: Option<u32>,
    current_origin: PathOrigin,
) -> bool {
    if best_idx == current_idx {
        return false;
    }
    if best_origin == PathOrigin::ManualBackup
        && matches!(
            current_origin,
            PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct
        )
    {
        return true;
    }
    let Some(cur) = current_score else {
        return true;
    };
    best_score.saturating_add(REOPT_MIN_GAIN_MS) <= cur
        && u64::from(best_score) * 100 <= u64::from(cur) * u64::from(100 - REOPT_MIN_IMPROVE_PCT)
}

async fn probe_candidates<G: MihomoGateway + 'static>(
    gateway: Arc<G>,
    candidates: &[(usize, CompiledPath)],
    target_url: &str,
    cancel: &CancellationToken,
) -> Option<HashMap<usize, u32>> {
    let sem = Arc::new(Semaphore::new(REOPT_CONCURRENCY));
    let url = target_url.to_owned();
    let mut set = JoinSet::new();
    for (idx, path) in candidates {
        let gw = Arc::clone(&gateway);
        let permit_sem = Arc::clone(&sem);
        let target = url.clone();
        let obj_name = path.obj_name.clone();
        let path_idx = *idx;
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                return (path_idx, None);
            };
            let rtt = gw.delay_proxy(&obj_name, &target, REOPT_TIMEOUT_MS).await.ok();
            (path_idx, rtt)
        });
    }

    let mut out = HashMap::new();
    loop {
        let joined = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                set.abort_all();
                return None;
            }
            res = set.join_next() => res,
        };
        let Some(res) = joined else {
            break;
        };
        if let Ok((idx, Some(rtt))) = res {
            out.insert(idx, rtt);
        }
    }
    Some(out)
}
