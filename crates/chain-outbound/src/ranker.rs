use crate::budget::{apply_slot_transition, format_path_label};
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::guard::{Clock, ExitGuardEngine, MihomoGateway};
use crate::history_filter::confirm_ranker_winner_live;
use crate::ranker_eval::{BACKOFF_SCHEDULE_SECS, record_outcomes_and_evaluate, schedule_next_rank_after_no_switch};
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_manual_degraded, is_path_broken, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason, PathOrigin};

const QUALITY_COOLDOWN_SECS: u64 = 900;
const KEEPWARM_INTERVAL_SECS: u64 = 14_400;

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

        let (active, pinned_pair, sub_map, relay_map, observed_ip) = {
            let mut state = lock.lock().await;
            let Some(active) = eligible_active_path(&state) else {
                return Ok(());
            };
            state.telemetry.active_time_slot = Some(slot);
            let slot_deferred = apply_slot_transition(&mut state.ranker, slot, now);
            let should_keepwarm = active.origin == PathOrigin::ManualPrimary
                || (state.ranker.next_rank_ts > 0 && now < state.ranker.next_rank_ts);
            if should_keepwarm {
                let paths = if now >= state.ranker.next_keepwarm_ts {
                    state.ranker.next_keepwarm_ts = now.saturating_add(KEEPWARM_INTERVAL_SECS);
                    Some(state.info.paths.clone())
                } else {
                    None
                };
                drop(state);
                self.finish_keepwarm_early(paths, &probe, slot_deferred).await;
                return Ok(());
            }

            let pinned_pair = state.ranker.pinned_challenger.as_deref().and_then(|pid| {
                let p = state.info.paths.iter().find(|p| p.path_id == pid)?;
                (!is_path_broken(&state, p, now)).then(|| p.clone())
            });
            if let Some(ref pinned) = pinned_pair {
                state.telemetry.shortlist = vec![format_path_label(&active), format_path_label(pinned)];
            }
            (
                active,
                pinned_pair,
                state.info.subscription_proxy_map.clone(),
                state.info.relay_proxy_map.clone(),
                state.telemetry.observed_exit_ip.clone(),
            )
        };

        let shortlist = match pinned_pair {
            Some(pinned) => vec![active.clone(), pinned],
            None => self.select_shortlist_unlocked(&lock, &probe, &active, now).await,
        };

        let can_afford = self.budget.lock().await.can_spend(
            exit_id,
            now,
            probe.per_exit_daily_budget_mb,
            probe.global_daily_budget_mb,
        );
        if !can_afford {
            let mut state = lock.lock().await;
            state.telemetry.state = ExitRuntimeState::DegradedGuard {
                active_path_obj: active.obj_name.clone(),
            };
            state.telemetry.message = Some("Daily throughput budget reached; Guard liveness only".to_owned());
            state.ranker.next_rank_ts = now.saturating_add(BACKOFF_SCHEDULE_SECS[0]);
            drop(state);
            self.bump_revision();
            return Ok(());
        }

        let Some((outcomes, bulk_failed)) = self
            .measure_shortlist_concurrent(
                exit_id,
                &exit_fp,
                &sub_map,
                &relay_map,
                observed_ip.as_deref(),
                &probe,
                &shortlist,
                now,
            )
            .await
        else {
            return Ok(());
        };
        if outcomes.is_empty() {
            lock.lock().await.telemetry.message =
                Some("Local network offline; skipped stability history recording".to_owned());
            self.bump_revision();
            return Ok(());
        }

        let (maybe_winner, active_last_rtt, baseline_ip, selector_group) =
            record_outcomes_and_evaluate(&lock, &outcomes, &bulk_failed, &shortlist, &active, now).await;

        let mut switched = false;
        if let Some((winner_idx, winner, winner_tp)) = maybe_winner {
            match confirm_ranker_winner_live(self.gateway.as_ref(), &winner, &active, active_last_rtt, &probe).await {
                Some(winner_rtt) => {
                    self.cache_recent_rtt(exit_id, &winner.obj_name, winner_rtt).await;
                    let ip_ok = self
                        .check_ranker_winner_ip(exit_id, &lock, &winner.obj_name, baseline_ip, &probe.ip_echo_url)
                        .await;
                    let Some(ip_ok) = ip_ok else {
                        return Ok(());
                    };
                    if ip_ok {
                        self.gateway
                            .select_group_proxy(&selector_group, &winner.obj_name)
                            .await?;
                        switched = promote_winner_path(&lock, winner_idx, &winner, winner_rtt, winner_tp, now).await;
                    }
                }
                None => {
                    lock.lock()
                        .await
                        .ranker
                        .histories
                        .entry(winner.path_id)
                        .or_default()
                        .consecutive_wins = 0;
                }
            }
        }

        if !switched {
            let mut state = lock.lock().await;
            state.telemetry.state = running_state(&active, is_manual_degraded(&state.info.paths, &active));
            schedule_next_rank_after_no_switch(&mut state.ranker, now);
            drop(state);
        }

        self.bump_revision();
        Ok(())
    }
    async fn finish_keepwarm_early(
        &self,
        paths: Option<Vec<CompiledPath>>,
        probe: &crate::model::ProbeSettings,
        slot_deferred: bool,
    ) {
        if let Some(paths) = paths {
            self.run_keepwarm_probes_unlocked(&paths, probe).await;
        }
        if slot_deferred {
            self.bump_revision();
        }
    }

    async fn check_ranker_winner_ip(
        &self,
        exit_id: &str,
        lock: &tokio::sync::Mutex<ExitGuardState>,
        obj_name: &str,
        baseline_ip: Option<String>,
        ip_echo_url: &str,
    ) -> Option<bool> {
        let Some(baseline) = baseline_ip else {
            return Some(true);
        };
        let observed = if let Some(cached) = self.cached_verified_ip(exit_id, obj_name).await {
            cached
        } else if let Ok(fetched) = self.gateway.fetch_exit_ip(obj_name, ip_echo_url).await {
            self.cache_verified_ip(exit_id, obj_name, &fetched).await;
            fetched
        } else {
            return Some(false);
        };
        if observed != baseline {
            self.invalidate_exit_ip_cache(exit_id).await;
            let mut state = lock.lock().await;
            state.telemetry.observed_exit_ip = Some(observed.clone());
            state.telemetry.state = ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift {
                    baseline_ip: baseline,
                    observed_ip: observed,
                },
            };
            state.telemetry.message = Some("Detected exit IP drift before Ranker switch; frozen".to_owned());
            drop(state);
            self.bump_revision();
            return None;
        }
        lock.lock().await.telemetry.observed_exit_ip = Some(observed);
        Some(true)
    }
}

async fn promote_winner_path(
    lock: &tokio::sync::Mutex<ExitGuardState>,
    winner_idx: usize,
    winner: &CompiledPath,
    winner_rtt: u32,
    winner_tp: u32,
    now: u64,
) -> bool {
    let mut state = lock.lock().await;
    let valid = state
        .info
        .paths
        .get(winner_idx)
        .is_some_and(|p| p.path_id == winner.path_id);
    if !valid || matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. }) {
        return false;
    }
    state.active_path_idx = winner_idx;
    apply_active_path_meta(&mut state.telemetry, winner);
    state.telemetry.last_rtt_ms = Some(winner_rtt);
    state.telemetry.last_throughput_kbps = Some(winner_tp);
    state.telemetry.state = running_state(winner, is_manual_degraded(&state.info.paths, winner));
    state.telemetry.message = Some(format!("Promoted higher quality path ({winner_tp} Kbps)"));
    state.ranker.cooldown_until_ts = now.saturating_add(QUALITY_COOLDOWN_SECS);
    state.ranker.backoff_step = 0;
    state.ranker.next_rank_ts = now.saturating_add(BACKOFF_SCHEDULE_SECS[0]);
    state.ranker.pinned_challenger = None;
    for h in state.ranker.histories.values_mut() {
        h.consecutive_wins = 0;
    }
    drop(state);
    true
}

fn eligible_active_path(state: &ExitGuardState) -> Option<CompiledPath> {
    if !state.info.healthy || state.info.paused || matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. }) {
        return None;
    }
    state.active_path().cloned()
}
