use crate::cluster::PathClusterKey;
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::failover_probe::{
    FAILOVER_SWEEP_BATCH, FAILOVER_SWEEP_TIMEOUT_MS, FAILOVER_WAVE1_SIZE, FAILOVER_WAVE1_TIMEOUT_MS, WaveProbeContext,
    diversify_candidates, take_rescue_batch, take_unpruned_batch,
};
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::{ExitGuardEngine, PROBE_TIMEOUT_MS, active_target_url};
use crate::model::ProbeSettings;
use crate::state_sync::{ordered_failover_indices, select_failback_target};
use crate::supervisor::{
    ExitGuardState, apply_active_path_meta, is_manual_degraded, is_path_broken, running_state, trip_breakers,
};
use crate::telemetry::{ExitRuntimeState, FreezeReason};
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::Mutex;

pub(crate) const FAILBACK_COOLDOWN_SECS: u64 = 600;
pub(crate) const FAILBACK_RECOVERY_STREAK: u32 = 3;

pub(crate) async fn diagnose_distinct_entry_fault<G: MihomoGateway>(
    gateway: &G,
    relay_probes: &[(String, String)],
    target_url: &str,
) -> FreezeReason {
    let mut probed_domains = HashSet::new();
    let mut picks = Vec::with_capacity(2);
    for (domain, proxy_name) in relay_probes {
        if probed_domains.insert(domain.as_str()) {
            picks.push(proxy_name.clone());
            if picks.len() >= 2 {
                break;
            }
        }
    }
    let results: Vec<bool> = stream::iter(picks)
        .map(|proxy_name| async move {
            gateway
                .delay_proxy(&proxy_name, target_url, FAILOVER_WAVE1_TIMEOUT_MS)
                .await
                .is_ok()
        })
        .buffer_unordered(2)
        .collect()
        .await;
    if results.into_iter().any(|ok| ok) {
        FreezeReason::ExitUnreachable
    } else {
        FreezeReason::NetworkOrRelayDown
    }
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub(crate) async fn try_recover_manual_primary_unlocked(
        &self,
        lock: &Arc<Mutex<ExitGuardState>>,
        probe: &ProbeSettings,
        target_url: &str,
        now: u64,
    ) -> Result<(), ChainError> {
        let prep = {
            let state = lock.lock().await;
            let cooldown_until = state
                .last_failover_ts
                .unwrap_or(0)
                .saturating_add(FAILBACK_COOLDOWN_SECS);
            if now < cooldown_until {
                return Ok(());
            }
            let Some((target_idx, target_path, is_primary)) = select_failback_target(&state, now) else {
                return Ok(());
            };
            (
                state.info.exit_id.clone(),
                state.info.selector_group.clone(),
                state.telemetry.baseline_exit_ip.clone(),
                target_idx,
                target_path,
                is_primary,
            )
        };
        let (exit_id, selector_group, baseline, target_idx, target_path, is_primary) = prep;

        if self
            .gateway
            .delay_proxy(&target_path.obj_name, target_url, PROBE_TIMEOUT_MS)
            .await
            .is_err()
        {
            let mut state = lock.lock().await;
            state.primary_recovery_streak = 0;
            trip_breakers(&mut state, &target_path, now);
            drop(state);
            return Ok(());
        }

        let ready = {
            let mut state = lock.lock().await;
            state.primary_recovery_streak = state.primary_recovery_streak.saturating_add(1);
            state.primary_recovery_streak >= FAILBACK_RECOVERY_STREAK
        };
        if !ready {
            return Ok(());
        }

        if let Some(baseline_ip) = baseline {
            let observed = if let Some(cached) = self.cached_verified_ip(&exit_id, &target_path.obj_name).await {
                cached
            } else {
                let Ok(fetched) = self
                    .gateway
                    .fetch_exit_ip(&target_path.obj_name, &probe.ip_echo_url)
                    .await
                else {
                    lock.lock().await.primary_recovery_streak = 0;
                    return Ok(());
                };
                self.cache_verified_ip(&exit_id, &target_path.obj_name, &fetched).await;
                fetched
            };
            if observed != baseline_ip {
                self.invalidate_exit_ip_cache(&exit_id).await;
                let mut state = lock.lock().await;
                state.primary_recovery_streak = 0;
                state.telemetry.observed_exit_ip = Some(observed.clone());
                state.telemetry.state = ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift {
                        baseline_ip,
                        observed_ip: observed,
                    },
                };
                state.telemetry.message = Some("Detected exit IP drift during manual failback; frozen".to_owned());
                drop(state);
                return Ok(());
            }
        }

        self.gateway
            .select_group_proxy(&selector_group, &target_path.obj_name)
            .await?;

        let mut state = lock.lock().await;
        if state
            .info
            .paths
            .get(target_idx)
            .is_some_and(|p| p.path_id == target_path.path_id)
            && !matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. })
        {
            state.active_path_idx = target_idx;
            state.primary_recovery_streak = 0;
            let degraded = is_manual_degraded(&state.info.paths, &target_path);
            apply_active_path_meta(&mut state.telemetry, &target_path);
            state.telemetry.state = running_state(&target_path, degraded);
            state.telemetry.message = Some(if is_primary {
                "Manual primary path recovered (3 consecutive checks); switched back".to_owned()
            } else {
                "Manual custom route recovered (3 consecutive checks); switched back".to_owned()
            });
        }
        Ok(())
    }

    pub(crate) async fn handle_hard_failure_unlocked(
        &self,
        lock: &Arc<Mutex<ExitGuardState>>,
        active: &CompiledPath,
        probe: &ProbeSettings,
        now: u64,
    ) -> Result<(), ChainError> {
        let (target_idx, exit_id, selector_group, baseline, relay_probes) = {
            let state = lock.lock().await;
            (
                state.target_idx,
                state.info.exit_id.clone(),
                state.info.selector_group.clone(),
                state.telemetry.baseline_exit_ip.clone(),
                state.info.relay_probes.clone(),
            )
        };
        let alt_idx = usize::from(target_idx == 0);
        if let Some(alt_url) = probe.targets.get(alt_idx)
            && self
                .gateway
                .delay_proxy(&active.obj_name, alt_url, FAILOVER_WAVE1_TIMEOUT_MS)
                .await
                .is_ok()
        {
            let mut state = lock.lock().await;
            state.target_idx = alt_idx;
            state.telemetry.consecutive_failures = 0;
            state.telemetry.message = Some("Primary probe target throttled; switched to backup target".to_owned());
            state.telemetry.state = running_state(active, is_manual_degraded(&state.info.paths, active));
            drop(state);
            return Ok(());
        }

        let (mut unbroken, tripped, diag_url) = {
            let mut state = lock.lock().await;
            trip_breakers(&mut state, active, now);
            let order =
                ordered_failover_indices(&state.info.paths, state.active_path_idx, state.info.strict_manual_only);
            let (mut unbroken_raw, mut tripped_raw) = (Vec::new(), Vec::new());
            for idx in order {
                let Some(path) = state.info.paths.get(idx) else {
                    continue;
                };
                if is_path_broken(&state, path, now) {
                    tripped_raw.push((idx, path.clone()));
                } else {
                    unbroken_raw.push((idx, path.clone()));
                }
            }
            (
                VecDeque::from(diversify_candidates(unbroken_raw, &active.entry_domain)),
                diversify_candidates(tripped_raw, &active.entry_domain),
                active_target_url(probe, state.target_idx),
            )
        };

        let mut cluster_fails: HashMap<PathClusterKey, u8> = HashMap::new();
        let mut failed_to_trip: Vec<CompiledPath> = Vec::new();
        let ctx = WaveProbeContext {
            exit_id: &exit_id,
            selector_group: &selector_group,
            lock,
            probe_url: &diag_url,
            ip_echo_url: &probe.ip_echo_url,
            baseline: baseline.as_deref(),
            now,
        };

        // Wave 1: fast diverse probe across distinct entry relays.
        let wave1: Vec<_> = unbroken.drain(..unbroken.len().min(FAILOVER_WAVE1_SIZE)).collect();
        if !wave1.is_empty()
            && self
                .probe_and_apply_wave(
                    &ctx,
                    wave1,
                    FAILOVER_WAVE1_TIMEOUT_MS,
                    &mut cluster_fails,
                    &mut failed_to_trip,
                )
                .await?
        {
            return Ok(());
        }

        // Wave 2+: sweep remaining unbroken paths, pruning repeatedly failing auto clusters.
        while !unbroken.is_empty() {
            let batch = take_unpruned_batch(&mut unbroken, &cluster_fails, FAILOVER_SWEEP_BATCH);
            if batch.is_empty() {
                break;
            }
            if self
                .probe_and_apply_wave(
                    &ctx,
                    batch,
                    FAILOVER_SWEEP_TIMEOUT_MS,
                    &mut cluster_fails,
                    &mut failed_to_trip,
                )
                .await?
            {
                return Ok(());
            }
        }

        // Final rescue wave: probe previously tripped paths in case transient failures cleared.
        let rescue_batch = take_rescue_batch(tripped, &cluster_fails, FAILOVER_WAVE1_SIZE);
        if !rescue_batch.is_empty() {
            let mut ignored_trips = Vec::new();
            if self
                .probe_and_apply_wave(
                    &ctx,
                    rescue_batch,
                    FAILOVER_SWEEP_TIMEOUT_MS,
                    &mut cluster_fails,
                    &mut ignored_trips,
                )
                .await?
            {
                return Ok(());
            }
        }

        let reason = diagnose_distinct_entry_fault(self.gateway.as_ref(), &relay_probes, &diag_url).await;
        let mut state = lock.lock().await;
        for dead in &failed_to_trip {
            trip_breakers(&mut state, dead, now);
        }
        if matches!(
            state.telemetry.state,
            ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift { .. }
            }
        ) {
            return Ok(());
        }
        state.telemetry.state = ExitRuntimeState::Frozen { reason: reason.clone() };
        state.telemetry.message = Some(match reason {
            FreezeReason::ExitUnreachable => "Relay reachable, fixed exit unreachable; switch exit manually".to_owned(),
            FreezeReason::NetworkOrRelayDown => "Relays unreachable or local network offline".to_owned(),
            FreezeReason::IpDrift { .. } => "Exit IP drift detected".to_owned(),
            FreezeReason::ExitNodeMissing => "Fixed exit node missing".to_owned(),
        });
        drop(state);
        Ok(())
    }
}
