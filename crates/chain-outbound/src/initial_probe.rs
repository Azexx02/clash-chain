use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::pool_slots::is_loopback_path;
use crate::supervisor::{ExitGuardState, apply_active_path_meta, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason, PathOrigin};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore, watch};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

const INITIAL_PROBE_CONCURRENCY: usize = 16;
const INITIAL_PROBE_TIMEOUT_MS: u32 = 2_000;
const TWO_HOP_PENALTY_MS: u32 = 15;

struct ExitProbeCtx<G, C> {
    exit_id: String,
    lock: Arc<Mutex<ExitGuardState>>,
    gateway: Arc<G>,
    clock: Arc<C>,
    sem: Arc<Semaphore>,
    change_tx: watch::Sender<u64>,
    target_url: String,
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
    let info = {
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
        state.info.clone()
    };

    for tier_indices in collect_priority_tiers(&info.paths, info.strict_manual_only) {
        let phase_a = collect_phase_a_candidates(&info.paths, &tier_indices);
        let mut best: Option<(usize, u32, u32)> = None;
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

struct ProbeCandidate {
    idx: usize,
    obj_name: String,
    hops_len: usize,
    first_hop: Option<(String, String)>,
}

fn collect_phase_a_candidates(paths: &[CompiledPath], tier_indices: &[usize]) -> Vec<ProbeCandidate> {
    let one_hop_indices: Vec<usize> = tier_indices
        .iter()
        .copied()
        .filter(|&idx| paths.get(idx).is_some_and(|p| p.hops.len() <= 1))
        .collect();
    let has_non_loopback = one_hop_indices
        .iter()
        .any(|&idx| paths.get(idx).is_some_and(|p| !is_loopback_path(p)));
    one_hop_indices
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
                first_hop: path.hops.first().map(|h| (h.source_id.clone(), h.fingerprint.clone())),
            })
        })
        .collect()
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
    let now = ctx.clock.now_unix_secs();
    let applied = {
        let mut state = ctx.lock.lock().await;
        let Some(winner_path) = state.info.paths.get(winner_idx).cloned() else {
            return;
        };
        let frozen = matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. });
        if frozen {
            None
        } else {
            state.active_path_idx = winner_idx;
            apply_active_path_meta(&mut state.telemetry, &winner_path);
            state.telemetry.last_rtt_ms = Some(winner_rtt);
            state.telemetry.last_check_ts = Some(now);
            state.telemetry.state = if ctx.is_active {
                running_state(&winner_path, winner_idx > 0)
            } else {
                ExitRuntimeState::Dormant
            };
            Some((state.info.selector_group.clone(), winner_path.obj_name))
        }
    };

    if let Some((selector_group, winner_obj)) = applied {
        let _ = ctx.gateway.select_group_proxy(&selector_group, &winner_obj).await;
        let next = ctx.change_tx.borrow().wrapping_add(1);
        let _ = ctx.change_tx.send(next);
    }
}

fn collect_priority_tiers(paths: &[CompiledPath], strict_manual_only: bool) -> Vec<Vec<usize>> {
    let mut tier0 = Vec::new();
    let mut tier1 = Vec::new();
    let mut tier2 = Vec::new();
    for (idx, path) in paths.iter().enumerate() {
        match path.origin {
            PathOrigin::ManualPrimary => tier0.push(idx),
            PathOrigin::ManualBackup => tier1.push(idx),
            PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct => tier2.push(idx),
        }
    }
    let has_manual = !tier0.is_empty() || !tier1.is_empty();
    let mut tiers = Vec::new();
    if !tier0.is_empty() {
        tiers.push(tier0);
    }
    if !tier1.is_empty() {
        tiers.push(tier1);
    }
    if !(strict_manual_only && has_manual) && !tier2.is_empty() {
        tiers.push(tier2);
    }
    tiers
}
