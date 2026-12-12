use crate::cluster::CompilePathHints;
use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::history_filter::PassiveTrafficSignal;
use crate::supervisor::{ExitGuardState, is_manual_degraded, running_state};
use crate::telemetry::PathOrigin;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

const PASSIVE_DEFER_RANK_SECS: u64 = 1_800;
const PASSIVE_WAKEUP_COOLDOWN_SECS: u64 = 120;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn export_compile_hints(&self) -> CompilePathHints {
        let relay_ingress_rtt_ms = self.relay_ingress_rtt.read().await.clone();
        let rtt_snapshot = self.recent_rtt_cache.read().await.clone();
        let mut exit_relay_priors = HashMap::new();
        let handles: Vec<Arc<Mutex<ExitGuardState>>> = self.exits.read().await.values().cloned().collect();
        for lock in handles {
            let state = lock.lock().await;
            let exit_fp = state.info.exit_fingerprint.clone();
            let exit_id = state.info.exit_id.clone();
            for path in state.info.paths.iter().filter(|p| p.hops.len() == 1) {
                let hop = &path.hops[0];
                let rtt = rtt_snapshot
                    .get(&(exit_id.clone(), path.obj_name.clone()))
                    .map_or(0, |(r, _)| *r);
                let hist_score = state.ranker.histories.get(&path.path_id).map_or(0.0, |h| {
                    let sr = h.success_pct() as f64 / 100.0;
                    crate::scoring::compute_route_utility(h.median_throughput_kbps(), h.median_ttfb_ms(), sr, 1)
                });
                if rtt > 0 || hist_score > 0.0 {
                    exit_relay_priors.insert(
                        (exit_fp.clone(), hop.source_id.clone(), hop.fingerprint.clone()),
                        (rtt, hist_score),
                    );
                }
            }
            drop(state);
        }
        CompilePathHints {
            relay_ingress_rtt_ms,
            exit_relay_priors,
        }
    }
}

pub(crate) fn apply_passive_signal_state(
    state: &mut ExitGuardState,
    active: &CompiledPath,
    sig: PassiveTrafficSignal,
    now: u64,
) {
    match sig {
        PassiveTrafficSignal::ActiveHealthy { defer_rank } => {
            state.telemetry.consecutive_failures = 0;
            state.ranker.passive_degrade_streak = 0;
            state.telemetry.message = None;
            state.telemetry.state = running_state(active, is_manual_degraded(&state.info.paths, active));
            if defer_rank && state.ranker.pinned_challenger.is_none() {
                state.ranker.next_rank_ts = state
                    .ranker
                    .next_rank_ts
                    .max(now.saturating_add(PASSIVE_DEFER_RANK_SECS));
            }
        }
        PassiveTrafficSignal::DegradedStall if active.origin != PathOrigin::ManualPrimary => {
            bump_degrade_wakeup(state, now);
        }
        PassiveTrafficSignal::DegradedStall | PassiveTrafficSignal::Neutral => {
            state.ranker.passive_degrade_streak = 0;
        }
    }
}

pub(crate) const fn bump_degrade_wakeup(state: &mut ExitGuardState, now: u64) {
    state.ranker.passive_degrade_streak = state.ranker.passive_degrade_streak.saturating_add(1);
    if state.ranker.passive_degrade_streak >= 2
        && now
            >= state
                .ranker
                .last_passive_wakeup_ts
                .saturating_add(PASSIVE_WAKEUP_COOLDOWN_SECS)
    {
        state.ranker.next_rank_ts = now;
        state.ranker.last_passive_wakeup_ts = now;
        state.ranker.passive_degrade_streak = 0;
    }
}
