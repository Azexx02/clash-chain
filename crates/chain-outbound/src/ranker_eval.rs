use crate::bottleneck::refresh_exit_bottleneck;
use crate::budget::ExitRankerState;
use crate::dag::CompiledPath;
use crate::history_filter::{MeasuredOutcome, qualifies_challenger_utility};
use crate::scoring::effective_path_utility;
use crate::supervisor::ExitGuardState;
use std::collections::HashSet;

const HYSTERESIS_K: u32 = 2;
const KEEPWARM_INTERVAL_SECS: u64 = 14_400;
const BOTTLENECK_BACKOFF_SECS: u64 = 21_600;
const PINNED_CONFIRM_SECS: u64 = 90;
pub(crate) const BACKOFF_SCHEDULE_SECS: [u64; 3] = [3_600, 7_200, 14_400];

pub(crate) async fn record_outcomes_and_evaluate(
    lock: &tokio::sync::Mutex<ExitGuardState>,
    outcomes: &[MeasuredOutcome],
    bulk_failed: &HashSet<String>,
    shortlist: &[CompiledPath],
    active: &CompiledPath,
    now: u64,
) -> (Option<(usize, CompiledPath, u32)>, Option<u32>, Option<String>, String) {
    let mut state = lock.lock().await;
    for outcome in outcomes {
        if outcome.ok && outcome.path.path_id == active.path_id {
            state.telemetry.last_throughput_kbps = Some(outcome.throughput_kbps);
        }
        let masked = !outcome.ok && outcome.path.hops.iter().any(|h| bulk_failed.contains(&h.source_id));
        if !masked {
            state
                .ranker
                .histories
                .entry(outcome.path.path_id.clone())
                .or_default()
                .record_with_ttfb(outcome.ok, outcome.throughput_kbps, outcome.ttfb_ms);
        }
    }
    refresh_exit_bottleneck(&mut state);
    let winner = evaluate_shortlist_winners(&mut state, shortlist, active, now);
    let info_out = (
        winner,
        state.telemetry.last_rtt_ms,
        state.telemetry.baseline_exit_ip.clone(),
        state.info.selector_group.clone(),
    );
    drop(state);
    info_out
}

pub(crate) fn schedule_next_rank_after_no_switch(ranker: &mut ExitRankerState, now: u64) {
    if ranker.pinned_challenger.is_some() {
        ranker.next_rank_ts = now.saturating_add(PINNED_CONFIRM_SECS);
    } else {
        let wait_secs = if ranker.bottleneck_detected {
            BOTTLENECK_BACKOFF_SECS
        } else {
            BACKOFF_SCHEDULE_SECS[ranker.backoff_step.min(BACKOFF_SCHEDULE_SECS.len() - 1)]
        };
        ranker.backoff_step = (ranker.backoff_step + 1).min(BACKOFF_SCHEDULE_SECS.len() - 1);
        ranker.next_rank_ts = now.saturating_add(wait_secs);
    }
    ranker.next_keepwarm_ts = now.saturating_add(KEEPWARM_INTERVAL_SECS);
}

fn evaluate_shortlist_winners(
    state: &mut ExitGuardState,
    shortlist: &[CompiledPath],
    active: &CompiledPath,
    now: u64,
) -> Option<(usize, CompiledPath, u32)> {
    let active_hist = state.ranker.histories.get(&active.path_id).cloned().unwrap_or_default();
    let (active_sr, active_tp, active_ttfb) = (
        active_hist.success_pct(),
        active_hist.median_throughput_kbps(),
        active_hist.median_ttfb_ms(),
    );

    let mut best_winner: Option<(usize, CompiledPath, u32, u64)> = None;
    let mut next_pin: Option<String> = None;

    for cand in shortlist.iter().filter(|p| p.path_id != active.path_id) {
        let (cand_sr, cand_tp, cand_ttfb) = state.ranker.histories.get(&cand.path_id).map_or((0, 0, 0), |h| {
            (h.success_pct(), h.median_throughput_kbps(), h.median_ttfb_ms())
        });
        let wins_round = qualifies_challenger_utility(
            active,
            cand,
            active_sr,
            active_tp,
            active_ttfb,
            cand_sr,
            cand_tp,
            cand_ttfb,
        );
        let hist = state.ranker.histories.entry(cand.path_id.clone()).or_default();
        hist.consecutive_wins = if wins_round { hist.consecutive_wins + 1 } else { 0 };
        if hist.consecutive_wins == 1 && next_pin.is_none() {
            next_pin = Some(cand.path_id.clone());
        }
        let util = effective_path_utility(cand_tp, cand_ttfb, cand.hops.len());
        if hist.consecutive_wins >= HYSTERESIS_K
            && let Some(idx) = state.info.paths.iter().position(|p| p.path_id == cand.path_id)
            && best_winner.as_ref().is_none_or(|(_, _, _, best_u)| util > *best_u)
        {
            best_winner = Some((idx, cand.clone(), cand_tp, util));
        }
    }
    state.ranker.pinned_challenger = next_pin;
    if now < state.ranker.cooldown_until_ts {
        return None;
    }
    best_winner.map(|(idx, path, tp, _)| (idx, path, tp))
}
