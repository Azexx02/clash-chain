use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::history_filter::verify_baseline_ip_match;
use crate::pool_slots::is_loopback_path;
use crate::state_sync::{ProbeCandidate, collect_initial_probe_tiers, collect_phase_a_candidates};
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_manual_degraded, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore, watch};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

const INITIAL_PROBE_CONCURRENCY: usize = 16;
const INITIAL_PROBE_TIMEOUT_MS: u32 = 3_500;
const TWO_HOP_PENALTY_MS: u32 = 15;

struct ExitProbeCtx<G, C> {
    exit_id: String,
    lock: Arc<Mutex<ExitGuardState>>,
    gateway: Arc<G>,
    clock: Arc<C>,
    sem: Arc<Semaphore>,
    change_tx: watch::Sender<u64>,
    target_url: String,
    ip_echo_url: String,
    is_active: bool,
    cancel: CancellationToken,
}

impl<G, C> Clone for ExitProbeCtx<G, C> {
    fn clone(&self) -> Self {
        Self {
            exit_id: self.exit_id.clone(),
            lock: Arc::clone(&self.lock),
            gateway: Arc::clone(&self.gateway),
            clock: Arc::clone(&self.clock),
            sem: Arc::clone(&self.sem),
            change_tx: self.change_tx.clone(),
            target_url: self.target_url.clone(),
            ip_echo_url: self.ip_echo_url.clone(),
            is_active: self.is_active,
            cancel: self.cancel.clone(),
        }
    }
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
        let mut set = JoinSet::new();
        for (exit_id, lock) in exit_entries {
            let is_active = active_exit_ids.contains(&exit_id);
            let ctx = ExitProbeCtx {
                exit_id,
                lock,
                gateway: Arc::clone(&self.gateway),
                clock: Arc::clone(&self.clock),
                sem: Arc::clone(&sem),
                change_tx: self.change_tx.clone(),
                target_url: target_url.clone(),
                ip_echo_url: probe.ip_echo_url.clone(),
                is_active,
                cancel: cancel.clone(),
            };
            set.spawn(async move {
                probe_single_exit_initial(ctx).await;
            });
        }

        loop {
            let joined = tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    set.abort_all();
                    return;
                }
                res = set.join_next() => res,
            };
            if joined.is_none() {
                break;
            }
        }
    }
}

async fn probe_single_exit_initial<G: MihomoGateway + 'static, C: Clock + 'static>(ctx: ExitProbeCtx<G, C>) {
    let (info, verified_active_idx) = {
        let state = ctx.lock.lock().await;
        if !state.info.healthy
            || state.info.paused
            || state.info.paths.is_empty()
            || matches!(
                state.telemetry.state,
                ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift { .. } | FreezeReason::ExitNodeMissing
                }
            )
        {
            return;
        }
        let verified = state.telemetry.last_rtt_ms.map(|_| state.active_path_idx);
        (state.info.clone(), verified)
    };

    for tier_indices in collect_initial_probe_tiers(&info.paths, info.strict_manual_only) {
        let mut best: Option<(usize, u32, u32)> = if let Some(cur_idx) = verified_active_idx
            && tier_indices.contains(&cur_idx)
            && let Some(cur_path) = info.paths.get(cur_idx)
            && let Ok(cur_rtt) = ctx
                .gateway
                .delay_proxy(&cur_path.obj_name, &ctx.target_url, INITIAL_PROBE_TIMEOUT_MS)
                .await
        {
            let cur_score = if cur_path.hops.len() >= 2 {
                cur_rtt.saturating_add(TWO_HOP_PENALTY_MS)
            } else {
                cur_rtt
            };
            Some((cur_idx, cur_score, cur_rtt))
        } else {
            None
        };

        let phase_a = collect_phase_a_candidates(&info.paths, &tier_indices);
        let mut failed_first_hops = HashSet::new();

        if !phase_a.is_empty() {
            let ok = run_phase(&ctx, phase_a, &mut best, Some(&mut failed_first_hops)).await;
            if !ok {
                return;
            }
        }

        let phase_b = collect_phase_b_candidates(&info.paths, &tier_indices, &failed_first_hops);
        if !phase_b.is_empty() && !run_phase(&ctx, phase_b, &mut best, None).await {
            return;
        }

        if best.is_some() {
            return;
        }
    }
}

fn collect_phase_b_candidates(
    paths: &[CompiledPath],
    tier_indices: &[usize],
    failed_first_hops: &HashSet<(String, String)>,
) -> Vec<ProbeCandidate> {
    let two_hop_indices: Vec<usize> = tier_indices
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
    let has_non_loopback = two_hop_indices
        .iter()
        .any(|&idx| paths.get(idx).is_some_and(|p| !is_loopback_path(p)));
    two_hop_indices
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

async fn run_phase<G: MihomoGateway + 'static, C: Clock + 'static>(
    ctx: &ExitProbeCtx<G, C>,
    candidates: Vec<ProbeCandidate>,
    best: &mut Option<(usize, u32, u32)>,
    mut failed_first_hops: Option<&mut HashSet<(String, String)>>,
) -> bool {
    let mut set = JoinSet::new();
    for cand in candidates {
        let gw = Arc::clone(&ctx.gateway);
        let permit_sem = Arc::clone(&ctx.sem);
        let target = ctx.target_url.clone();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                return (cand.idx, cand.hops_len, cand.first_hop, None);
            };
            let rtt = gw
                .delay_proxy(&cand.obj_name, &target, INITIAL_PROBE_TIMEOUT_MS)
                .await
                .ok();
            (cand.idx, cand.hops_len, cand.first_hop, rtt)
        });
    }

    loop {
        let joined = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => {
                set.abort_all();
                return false;
            }
            res = set.join_next() => res,
        };
        let Some(res) = joined else {
            break;
        };
        let Ok((idx, hops_len, first_hop, maybe_rtt)) = res else {
            continue;
        };
        let Some(rtt) = maybe_rtt else {
            if hops_len == 1
                && let Some(key) = first_hop
                && let Some(ref mut set_ref) = failed_first_hops
            {
                set_ref.insert(key);
            }
            continue;
        };
        let score = if hops_len >= 2 {
            rtt.saturating_add(TWO_HOP_PENALTY_MS)
        } else {
            rtt
        };
        if best.is_none_or(|(b_idx, b_score, _)| (score, idx) < (b_score, b_idx)) {
            *best = Some((idx, score, rtt));
            apply_progressive_winner(ctx, idx, rtt).await;
        }
    }
    true
}

async fn apply_progressive_winner<G: MihomoGateway + 'static, C: Clock + 'static>(
    ctx: &ExitProbeCtx<G, C>,
    winner_idx: usize,
    winner_rtt: u32,
) {
    let pre = {
        let state = ctx.lock.lock().await;
        let Some(winner_path) = state.info.paths.get(winner_idx).cloned() else {
            return;
        };
        if matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. }) {
            return;
        }
        (winner_path, state.telemetry.baseline_exit_ip.clone())
    };
    let (winner_path, maybe_baseline) = pre;
    let mut verified_observed_ip = None;
    if let Some(baseline) = maybe_baseline {
        match verify_baseline_ip_match(ctx.gateway.as_ref(), &winner_path.obj_name, &ctx.ip_echo_url, &baseline).await {
            None => return,
            Some(Ok(ip)) => verified_observed_ip = Some(ip),
            Some(Err(observed)) => {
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
                let _ = ctx.change_tx.send(ctx.change_tx.borrow().wrapping_add(1));
                return;
            }
        }
    }

    let now = ctx.clock.now_unix_secs();
    let applied = {
        let mut state = ctx.lock.lock().await;
        let Some(current_slot_path) = state.info.paths.get(winner_idx).cloned() else {
            return;
        };
        if current_slot_path.path_id != winner_path.path_id
            || matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. })
        {
            None
        } else {
            state.active_path_idx = winner_idx;
            apply_active_path_meta(&mut state.telemetry, &current_slot_path);
            state.telemetry.last_rtt_ms = Some(winner_rtt);
            state.telemetry.last_check_ts = Some(now);
            if let Some(ip) = verified_observed_ip {
                state.telemetry.observed_exit_ip = Some(ip);
            }
            state.telemetry.state = if ctx.is_active {
                running_state(
                    &current_slot_path,
                    is_manual_degraded(&state.info.paths, &current_slot_path),
                )
            } else {
                ExitRuntimeState::Dormant
            };
            Some((state.info.selector_group.clone(), current_slot_path.obj_name))
        }
    };

    if let Some((selector_group, winner_obj)) = applied {
        let _ = ctx.gateway.select_group_proxy(&selector_group, &winner_obj).await;
        let next = ctx.change_tx.borrow().wrapping_add(1);
        let _ = ctx.change_tx.send(next);
    }
}
