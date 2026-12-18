use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::{ExitGuardEngine, PROBE_TIMEOUT_MS, active_target_url};
use crate::supervisor::ExitGuardState;
use crate::telemetry::{ExitRuntimeState, FreezeReason};
use std::sync::Arc;
use tokio::sync::Mutex;

pub(crate) const STANDBY_LIVENESS_INTERVAL_SECS: u64 = 600;

const fn is_hard_frozen(state: &ExitRuntimeState) -> bool {
    matches!(
        state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. } | FreezeReason::ExitNodeMissing
        }
    )
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn standby_exit_ids(&self) -> Vec<String> {
        let active = self.active_exit_ids.read().await.clone();
        self.exits
            .read()
            .await
            .keys()
            .filter(|id| !active.contains(*id))
            .cloned()
            .collect()
    }

    pub async fn tick_standby_exit(&self, exit_id: &str) -> Result<(), ChainError> {
        let probe = self.probe.read().await.clone();
        if !probe.enabled || self.active_exit_ids.read().await.contains(exit_id) {
            return Ok(());
        }
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return Ok(());
        };
        let now = self.clock.now_unix_secs();
        let Some((active, target_url)) = self.snapshot_standby_target(&lock, &probe, now).await else {
            return Ok(());
        };

        let first = self
            .gateway
            .delay_proxy(&active.obj_name, &target_url, PROBE_TIMEOUT_MS)
            .await;
        let probe_res = match first {
            Ok(rtt) => Ok(rtt),
            Err(_) => {
                self.gateway
                    .delay_proxy(&active.obj_name, &target_url, PROBE_TIMEOUT_MS)
                    .await
            }
        };

        match probe_res {
            Ok(rtt) => {
                self.cache_recent_rtt(exit_id, &active.obj_name, rtt).await;
                let still_standby = !self.active_exit_ids.read().await.contains(exit_id);
                let mut state = lock.lock().await;
                state.telemetry.consecutive_failures = 0;
                state.telemetry.last_rtt_ms = Some(rtt);
                if still_standby && !is_hard_frozen(&state.telemetry.state) {
                    state.telemetry.state = ExitRuntimeState::Dormant;
                }
            }
            Err(_) => {
                self.handle_hard_failure_unlocked(&lock, &active, &probe, now).await?;
                if !self.active_exit_ids.read().await.contains(exit_id) {
                    let mut state = lock.lock().await;
                    if !matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. }) {
                        state.telemetry.state = ExitRuntimeState::Dormant;
                        state.telemetry.message = Some("Standby route switched to healthy path".to_owned());
                    }
                }
            }
        }
        self.bump_revision();
        Ok(())
    }

    async fn snapshot_standby_target(
        &self,
        lock: &Arc<Mutex<ExitGuardState>>,
        probe: &crate::model::ProbeSettings,
        now: u64,
    ) -> Option<(crate::dag::CompiledPath, String)> {
        let mut state = lock.lock().await;
        if !state.info.healthy || state.info.paused || is_hard_frozen(&state.telemetry.state) {
            return None;
        }
        if state
            .last_standby_check_ts
            .is_some_and(|ts| now < ts.saturating_add(STANDBY_LIVENESS_INTERVAL_SECS))
        {
            return None;
        }
        let active = state.active_path()?.clone();
        state.last_standby_check_ts = Some(now);
        state.telemetry.last_check_ts = Some(now);
        let target_url = active_target_url(probe, state.target_idx);
        drop(state);
        Some((active, target_url))
    }
}
