use crate::bottleneck::refresh_exit_bottleneck;
use crate::budget::{apply_slot_transition, format_path_label, qualifies_challenger};
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::guard::{Clock, ExitGuardEngine, MihomoGateway};
use crate::model::ProbeSettings;
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_path_broken, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason, PathOrigin};
use std::collections::HashSet;

const STAGE1_TIMEOUT_MS: u32 = 5_000;
const SHORTLIST_TARGET: usize = 5;
const HYSTERESIS_K: u32 = 2;
const QUALITY_COOLDOWN_SECS: u64 = 900;
const KEEPWARM_INTERVAL_SECS: u64 = 14_400;
const BOTTLENECK_BACKOFF_SECS: u64 = 21_600;
const BACKOFF_SCHEDULE_SECS: [u64; 3] = [3_600, 7_200, 14_400];

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn rank_tick_exit(&self, exit_id: &str) -> Result<(), ChainError> {
        let probe = self.probe.read().await.clone();
        let is_active = self.active_exit_ids.read().await.contains(exit_id);
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return Ok(());
        };
        if !probe.enabled || !is_active {
            return Ok(());
        }

        let now = self.clock.now_unix_secs();
        let exit_fp = {
            let guard = lock.lock().await;
            guard.info.exit_fingerprint.clone()
        };
        let (slot, _) = self.current_slot_env(&exit_fp).await;
        let mut state = lock.lock().await;
        let Some(active) = eligible_active_path(&state) else {
            return Ok(());
        };
        state.telemetry.active_time_slot = Some(slot);
        let slot_deferred = apply_slot_transition(&mut state.ranker, slot, now);
        if active.origin == PathOrigin::ManualPrimary
            || (state.ranker.next_rank_ts > 0 && now < state.ranker.next_rank_ts)
        {
            if now >= state.ranker.next_keepwarm_ts {
                self.run_keepwarm_probes(&state, &probe).await;
                state.ranker.next_keepwarm_ts = now.saturating_add(KEEPWARM_INTERVAL_SECS);
            }
            drop(state);
            if slot_deferred {
                self.bump_revision();
            }
            return Ok(());
        }

        let shortlist = self.select_shortlist(&mut state, &probe, &active, now).await;
        state.telemetry.shortlist = shortlist.iter().map(format_path_label).collect();

        let can_afford = self.budget.lock().await.can_spend(
            exit_id,
            now,
            probe.per_exit_daily_budget_mb,
            probe.global_daily_budget_mb,
        );
        if !can_afford {
            state.telemetry.state = ExitRuntimeState::DegradedGuard {
                active_path_obj: active.obj_name.clone(),
            };
            state.telemetry.message = Some("Daily throughput budget reached; Guard liveness only".to_owned());
            state.ranker.next_rank_ts = now.saturating_add(BACKOFF_SCHEDULE_SECS[0]);
            drop(state);
            self.bump_revision();
            return Ok(());
        }

        self.measure_shortlist_paths(exit_id, &mut state, &probe, &shortlist, &active, now)
            .await;
        refresh_exit_bottleneck(&mut state);
        let switched = self
            .evaluate_and_switch(&mut state, &probe, &shortlist, &active, now)
            .await?;

        if !switched {
            state.telemetry.state = running_state(&active, state.active_path_idx > 0);
            let wait_secs = if state.ranker.bottleneck_detected {
                BOTTLENECK_BACKOFF_SECS
            } else {
                BACKOFF_SCHEDULE_SECS[state.ranker.backoff_step.min(BACKOFF_SCHEDULE_SECS.len() - 1)]
            };
            state.ranker.backoff_step = (state.ranker.backoff_step + 1).min(BACKOFF_SCHEDULE_SECS.len() - 1);
            state.ranker.next_rank_ts = now.saturating_add(wait_secs);
            state.ranker.next_keepwarm_ts = now.saturating_add(KEEPWARM_INTERVAL_SECS);
        }

        drop(state);
        self.bump_revision();
        Ok(())
    }

    async fn select_shortlist(
        &self,
        state: &mut ExitGuardState,
        probe: &ProbeSettings,
        active: &CompiledPath,
        now: u64,
    ) -> Vec<CompiledPath> {
        let mut picked = vec![active.clone()];
        let mut used_ids: HashSet<String> = HashSet::from([active.path_id.clone()]);
        let mut used_entries: HashSet<String> = HashSet::from([active.entry_domain.clone()]);

        let backups: Vec<CompiledPath> = state
            .info
            .paths
            .iter()
            .filter(|p| p.origin == PathOrigin::ManualBackup && !is_path_broken(state, p, now))
            .cloned()
            .collect();
        let has_backups = !backups.is_empty();
        let has_real_path = state
            .info
            .paths
            .iter()
            .any(|p| !is_path_broken(state, p, now) && !crate::pool_slots::is_loopback_path(p));
        let mut prior_pool = if has_backups {
            backups
        } else {
            state
                .info
                .paths
                .iter()
                .filter(|p| {
                    p.origin == PathOrigin::Auto1Hop
                        && !is_path_broken(state, p, now)
                        && (!has_real_path || !crate::pool_slots::is_loopback_path(p))
                })
                .cloned()
                .collect()
        };
        self.sort_paths_by_prior(&mut prior_pool, &state.info.exit_fingerprint, now)
            .await;

        let remaining_pool: Vec<CompiledPath> = if has_backups {
            prior_pool
                .iter()
                .filter(|p| !used_ids.contains(&p.path_id))
                .cloned()
                .collect()
        } else {
            state
                .info
                .paths
                .iter()
                .filter(|p| {
                    !used_ids.contains(&p.path_id)
                        && !is_path_broken(state, p, now)
                        && (!has_real_path || !crate::pool_slots::is_loopback_path(p))
                })
                .cloned()
                .collect()
        };
        pick_distinct_and_pinned(
            &prior_pool,
            &remaining_pool,
            state.ranker.pinned_challenger.as_deref(),
            &mut used_ids,
            &mut used_entries,
            &mut picked,
        );
        let remaining: Vec<CompiledPath> = remaining_pool
            .into_iter()
            .filter(|p| !used_ids.contains(&p.path_id))
            .collect();
        if !remaining.is_empty() {
            let offset = state.ranker.exploration_cursor % remaining.len();
            state.ranker.exploration_cursor = state.ranker.exploration_cursor.wrapping_add(1);
            for cand in remaining.iter().cycle().take(remaining.len()).skip(offset) {
                if picked.len() >= SHORTLIST_TARGET {
                    break;
                }
                if cand.origin != PathOrigin::Auto2Hop || self.pass_2hop_stage1_filter(state, cand, probe).await {
                    used_ids.insert(cand.path_id.clone());
                    picked.push(cand.clone());
                }
            }
        }
        picked
    }

    async fn pass_2hop_stage1_filter(
        &self,
        state: &ExitGuardState,
        path: &CompiledPath,
        probe: &ProbeSettings,
    ) -> bool {
        let target_url = probe
            .targets
            .first()
            .map_or("https://cp.cloudflare.com/generate_204", String::as_str);
        let Ok(rtt_2hop) = self
            .gateway
            .delay_proxy(&path.obj_name, target_url, STAGE1_TIMEOUT_MS)
            .await
        else {
            return false;
        };
        if rtt_2hop > probe.max_2hop_rtt_ms {
            return false;
        }
        if let Some(hop1) = path.hops.first()
            && let Some(one_hop) = state
                .info
                .paths
                .iter()
                .find(|p| p.hops.as_slice() == std::slice::from_ref(hop1))
            && let Ok(rtt_1hop) = self
                .gateway
                .delay_proxy(&one_hop.obj_name, target_url, STAGE1_TIMEOUT_MS)
                .await
        {
            let delta = i32::try_from(rtt_2hop).unwrap_or(i32::MAX) - i32::try_from(rtt_1hop).unwrap_or(0);
            return delta <= probe.max_detour_ms;
        }
        true
    }

    async fn evaluate_and_switch(
        &self,
        state: &mut ExitGuardState,
        probe: &ProbeSettings,
        shortlist: &[CompiledPath],
        active: &CompiledPath,
        now: u64,
    ) -> Result<bool, ChainError> {
        let active_hist = state.ranker.histories.get(&active.path_id).cloned().unwrap_or_default();
        let active_sr = active_hist.success_pct();
        let active_tp = active_hist.median_throughput_kbps();

        let mut best_winner: Option<(usize, CompiledPath, u32)> = None;
        let mut next_pin: Option<String> = None;

        for cand in shortlist.iter().filter(|p| p.path_id != active.path_id) {
            let (cand_sr, cand_tp) = state
                .ranker
                .histories
                .get(&cand.path_id)
                .map_or((0, 0), |h| (h.success_pct(), h.median_throughput_kbps()));
            let wins_round = qualifies_challenger(active, cand, active_sr, active_tp, cand_sr, cand_tp);
            let hist = state.ranker.histories.entry(cand.path_id.clone()).or_default();
            hist.consecutive_wins = if wins_round { hist.consecutive_wins + 1 } else { 0 };
            if hist.consecutive_wins == 1 && next_pin.is_none() {
                next_pin = Some(cand.path_id.clone());
            }
            if hist.consecutive_wins >= HYSTERESIS_K
                && let Some(idx) = state.info.paths.iter().position(|p| p.path_id == cand.path_id)
                && best_winner.as_ref().is_none_or(|(_, _, best_tp)| cand_tp > *best_tp)
            {
                best_winner = Some((idx, cand.clone(), cand_tp));
            }
        }
        state.ranker.pinned_challenger = next_pin;

        let Some((winner_idx, winner, winner_tp)) = best_winner else {
            return Ok(false);
        };
        if now < state.ranker.cooldown_until_ts {
            return Ok(false);
        }

        if let Some(baseline) = state.telemetry.baseline_exit_ip.clone() {
            let observed = self.gateway.fetch_exit_ip(&winner.obj_name, &probe.ip_echo_url).await?;
            state.telemetry.observed_exit_ip = Some(observed.clone());
            if observed != baseline {
                state.telemetry.state = ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift {
                        baseline_ip: baseline,
                        observed_ip: observed,
                    },
                };
                state.telemetry.message = Some("Detected exit IP drift before Ranker switch; frozen".to_owned());
                return Ok(true);
            }
        }

        self.gateway
            .select_group_proxy(&state.info.selector_group, &winner.obj_name)
            .await?;
        state.active_path_idx = winner_idx;
        apply_active_path_meta(&mut state.telemetry, &winner);
        state.telemetry.last_throughput_kbps = Some(winner_tp);
        state.telemetry.state = running_state(&winner, false);
        state.telemetry.message = Some(format!("Promoted higher quality path ({winner_tp} Kbps)"));
        state.ranker.cooldown_until_ts = now.saturating_add(QUALITY_COOLDOWN_SECS);
        state.ranker.backoff_step = 0;
        state.ranker.next_rank_ts = now.saturating_add(BACKOFF_SCHEDULE_SECS[0]);
        state.ranker.pinned_challenger = None;
        for h in state.ranker.histories.values_mut() {
            h.consecutive_wins = 0;
        }
        Ok(true)
    }
}

fn eligible_active_path(state: &ExitGuardState) -> Option<CompiledPath> {
    if !state.info.healthy || state.info.paused || matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. }) {
        return None;
    }
    state.active_path().cloned()
}

fn pick_distinct_and_pinned(
    prior_pool: &[CompiledPath],
    candidate_pool: &[CompiledPath],
    pinned_id: Option<&str>,
    used_ids: &mut HashSet<String>,
    used_entries: &mut HashSet<String>,
    picked: &mut Vec<CompiledPath>,
) {
    for path in prior_pool {
        if picked.len() >= 3 {
            break;
        }
        if !used_ids.contains(&path.path_id) && used_entries.insert(path.entry_domain.clone()) {
            used_ids.insert(path.path_id.clone());
            picked.push(path.clone());
        }
    }
    if let Some(pid) = pinned_id
        && let Some(pinned) = candidate_pool.iter().find(|p| p.path_id == pid)
        && used_ids.insert(pinned.path_id.clone())
    {
        picked.push(pinned.clone());
    }
}
