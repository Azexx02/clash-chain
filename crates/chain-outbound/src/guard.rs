use crate::budget::BudgetLedger;
use crate::compiler::CompilationOutput;
use crate::dag::CompiledPath;
use crate::error::ChainError;
pub use crate::gateway::{Clock, MihomoGateway, SystemClock};
use crate::history::HistoryStore;
use crate::model::ProbeSettings;
use crate::supervisor::{
    ExitGuardState, apply_active_path_meta, diagnose_distinct_entry_fault, is_path_broken, running_state,
    trip_breakers, try_recover_manual_primary,
};
use crate::telemetry::{ExitIpCheckResult, ExitRuntimeState, ExitTelemetry, FreezeReason, PathOrigin};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock, watch};

const MAX_FAILURE_THRESHOLD: u32 = 2;
const PROBE_TIMEOUT_MS: u32 = 5_000;

pub struct ExitGuardEngine<G, C = SystemClock> {
    pub(crate) gateway: Arc<G>,
    pub(crate) clock: Arc<C>,
    pub(crate) probe: RwLock<ProbeSettings>,
    pub(crate) static_active_exit_ids: RwLock<BTreeSet<String>>,
    pub(crate) active_exit_ids: RwLock<BTreeSet<String>>,
    pub(crate) exits: RwLock<HashMap<String, Arc<Mutex<ExitGuardState>>>>,
    pub(crate) baselines: RwLock<HashMap<String, String>>,
    pub(crate) history: RwLock<HistoryStore>,
    pub(crate) network_id: RwLock<String>,
    pub(crate) budget: Mutex<BudgetLedger>,
    pub(crate) change_tx: watch::Sender<u64>,
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub fn new(gateway: Arc<G>, clock: Arc<C>, probe: ProbeSettings) -> Self {
        let (change_tx, _) = watch::channel(0u64);
        Self {
            gateway,
            clock,
            probe: RwLock::new(probe),
            static_active_exit_ids: RwLock::new(BTreeSet::new()),
            active_exit_ids: RwLock::new(BTreeSet::new()),
            exits: RwLock::new(HashMap::new()),
            baselines: RwLock::new(HashMap::new()),
            history: RwLock::new(HistoryStore::default()),
            network_id: RwLock::new("default-net".to_owned()),
            budget: Mutex::new(BudgetLedger::default()),
            change_tx,
        }
    }

    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.change_tx.subscribe()
    }

    pub async fn sync_compilation(&self, compilation: &CompilationOutput, probe: ProbeSettings) {
        *self.probe.write().await = probe;
        *self.static_active_exit_ids.write().await = compilation.active_exit_ids.clone();
        *self.active_exit_ids.write().await = compilation.active_exit_ids.clone();

        let baselines = self.baselines.read().await.clone();
        let mut next = HashMap::new();
        for (exit_id, info) in &compilation.compiled_exits {
            let is_active = compilation.active_exit_ids.contains(exit_id);
            let mut state = ExitGuardState::new(info.clone(), is_active, baselines.get(exit_id).cloned());
            if is_active && info.healthy && !info.paused {
                let idx = self.pick_cold_start_path_idx(info).await;
                if idx > 0 && idx < state.info.paths.len() {
                    state.active_path_idx = idx;
                    apply_active_path_meta(&mut state.telemetry, &state.info.paths[idx]);
                }
            }
            next.insert(exit_id.clone(), Arc::new(Mutex::new(state)));
        }
        *self.exits.write().await = next;
        self.bump_revision();
    }

    pub async fn snapshot_telemetry(&self) -> HashMap<String, ExitTelemetry> {
        let handles: Vec<(String, Arc<Mutex<ExitGuardState>>)> = self
            .exits
            .read()
            .await
            .iter()
            .map(|(id, lock)| (id.clone(), Arc::clone(lock)))
            .collect();
        let mut out = HashMap::with_capacity(handles.len());
        for (id, lock) in handles {
            out.insert(id, lock.lock().await.telemetry.clone());
        }
        out
    }

    pub async fn verify_exit_ip(&self, exit_id: &str) -> Result<ExitIpCheckResult, ChainError> {
        let lock = self
            .exits
            .read()
            .await
            .get(exit_id)
            .cloned()
            .ok_or_else(|| ChainError::ExitNotFound {
                exit_id: exit_id.to_owned(),
            })?;
        let path_obj = {
            let guard = lock.lock().await;
            guard
                .active_path()
                .map(|p| p.obj_name.clone())
                .ok_or_else(|| ChainError::IpProbe {
                    detail: format!("exit '{exit_id}' has no active path"),
                })?
        };
        let ip_echo_url = self.probe.read().await.ip_echo_url.clone();
        let observed_ip = self.gateway.fetch_exit_ip(&path_obj, &ip_echo_url).await?;

        let mut baselines = self.baselines.write().await;
        let baseline = baselines
            .entry(exit_id.to_owned())
            .or_insert_with(|| observed_ip.clone())
            .clone();
        drop(baselines);

        let matches_baseline = observed_ip == baseline;
        let mut guard = lock.lock().await;
        guard.telemetry.baseline_exit_ip = Some(baseline.clone());
        guard.telemetry.observed_exit_ip = Some(observed_ip.clone());
        if !matches_baseline {
            guard.telemetry.state = ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift {
                    baseline_ip: baseline.clone(),
                    observed_ip: observed_ip.clone(),
                },
            };
            guard.telemetry.message = Some("Detected exit IP drift; optimization frozen".to_owned());
        }
        drop(guard);
        self.bump_revision();
        Ok(ExitIpCheckResult {
            exit_id: exit_id.to_owned(),
            path_obj,
            observed_ip,
            baseline_ip: Some(baseline),
            matches_baseline,
        })
    }

    pub async fn tick_exit(&self, exit_id: &str) -> Result<(), ChainError> {
        let is_active = self.active_exit_ids.read().await.contains(exit_id);
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return Ok(());
        };
        let probe = self.probe.read().await.clone();
        if !probe.enabled || !is_active {
            return Ok(());
        }

        let mut state = lock.lock().await;
        if !state.info.healthy || state.info.paused {
            return Ok(());
        }
        if matches!(
            state.telemetry.state,
            ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift { .. } | FreezeReason::ExitNodeMissing
            }
        ) {
            return Ok(());
        }

        let Some(active) = state.active_path().cloned() else {
            return Ok(());
        };
        let target_url = active_target_url(&probe, state.target_idx);
        let now = self.clock.now_unix_secs();
        state.telemetry.last_check_ts = Some(now);

        match self
            .gateway
            .delay_proxy(&active.obj_name, &target_url, PROBE_TIMEOUT_MS)
            .await
        {
            Ok(rtt) => {
                self.handle_probe_success(&mut state, &active, rtt, &probe, &target_url, now)
                    .await?;
            }
            Err(_) => {
                state.telemetry.consecutive_failures += 1;
                if state.telemetry.consecutive_failures < MAX_FAILURE_THRESHOLD {
                    state.telemetry.message = Some("Probe timed out once; awaiting confirmation".to_owned());
                } else {
                    self.handle_hard_failure(&mut state, &active, &probe, now).await?;
                }
            }
        }
        drop(state);
        self.bump_revision();
        Ok(())
    }

    async fn handle_probe_success(
        &self,
        state: &mut ExitGuardState,
        active: &CompiledPath,
        rtt: u32,
        probe: &ProbeSettings,
        target_url: &str,
        now: u64,
    ) -> Result<(), ChainError> {
        state.telemetry.consecutive_failures = 0;
        state.telemetry.last_rtt_ms = Some(rtt);
        state.telemetry.message = None;
        if state.telemetry.baseline_exit_ip.is_none()
            && let Ok(ip) = self.gateway.fetch_exit_ip(&active.obj_name, &probe.ip_echo_url).await
        {
            self.baselines
                .write()
                .await
                .insert(state.info.exit_id.clone(), ip.clone());
            state.telemetry.baseline_exit_ip = Some(ip.clone());
            state.telemetry.observed_exit_ip = Some(ip);
        }
        state.telemetry.state = running_state(active, state.active_path_idx > 0);
        try_recover_manual_primary(self.gateway.as_ref(), state, probe, target_url, now).await
    }

    async fn handle_hard_failure(
        &self,
        state: &mut ExitGuardState,
        active: &CompiledPath,
        probe: &ProbeSettings,
        now: u64,
    ) -> Result<(), ChainError> {
        let alt_idx = usize::from(state.target_idx == 0);
        if let Some(alt_url) = probe.targets.get(alt_idx)
            && self
                .gateway
                .delay_proxy(&active.obj_name, alt_url, PROBE_TIMEOUT_MS)
                .await
                .is_ok()
        {
            state.target_idx = alt_idx;
            state.telemetry.consecutive_failures = 0;
            state.telemetry.message = Some("Primary probe target throttled; switched to backup target".to_owned());
            state.telemetry.state = running_state(active, state.active_path_idx > 0);
            return Ok(());
        }

        trip_breakers(state, active, now);
        if let Some((idx, candidate)) = self.pick_healthy_candidate(state, probe, now).await? {
            self.gateway
                .select_group_proxy(&state.info.selector_group, &candidate.obj_name)
                .await?;
            state.active_path_idx = idx;
            state.last_failover_ts = Some(now);
            state.primary_recovery_streak = 0;
            state.telemetry.consecutive_failures = 0;
            apply_active_path_meta(&mut state.telemetry, &candidate);
            state.telemetry.state = if matches!(candidate.origin, PathOrigin::ManualPrimary | PathOrigin::ManualBackup)
            {
                ExitRuntimeState::ManualRunning {
                    active_path_obj: candidate.obj_name,
                    degraded: idx > 0,
                }
            } else {
                ExitRuntimeState::DegradedGuard {
                    active_path_obj: candidate.obj_name,
                }
            };
            state.telemetry.message = Some("Switched to surviving backup/fallback path".to_owned());
            return Ok(());
        }

        if matches!(
            state.telemetry.state,
            ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift { .. }
            }
        ) {
            return Ok(());
        }

        let target_url = active_target_url(probe, state.target_idx);
        let reason = diagnose_distinct_entry_fault(self.gateway.as_ref(), &state.info.relay_probes, &target_url).await;
        state.telemetry.state = ExitRuntimeState::Frozen { reason: reason.clone() };
        state.telemetry.message = Some(match reason {
            FreezeReason::ExitUnreachable => "Relay reachable, fixed exit unreachable; switch exit manually".to_owned(),
            FreezeReason::NetworkOrRelayDown => "Relays unreachable or local network offline".to_owned(),
            FreezeReason::IpDrift { .. } => "Exit IP drift detected".to_owned(),
            FreezeReason::ExitNodeMissing => "Fixed exit node missing".to_owned(),
        });
        Ok(())
    }

    async fn pick_healthy_candidate(
        &self,
        state: &mut ExitGuardState,
        probe: &ProbeSettings,
        now: u64,
    ) -> Result<Option<(usize, CompiledPath)>, ChainError> {
        let target_url = active_target_url(probe, state.target_idx);
        let paths = state.info.paths.clone();

        for (idx, path) in paths.iter().enumerate() {
            if idx == state.active_path_idx || is_path_broken(state, path, now) {
                continue;
            }
            if self
                .gateway
                .delay_proxy(&path.obj_name, &target_url, PROBE_TIMEOUT_MS)
                .await
                .is_err()
            {
                continue;
            }
            if let Some(baseline) = &state.telemetry.baseline_exit_ip {
                let Ok(observed) = self.gateway.fetch_exit_ip(&path.obj_name, &probe.ip_echo_url).await else {
                    continue;
                };
                state.telemetry.observed_exit_ip = Some(observed.clone());
                if observed != *baseline {
                    state.telemetry.state = ExitRuntimeState::Frozen {
                        reason: FreezeReason::IpDrift {
                            baseline_ip: baseline.clone(),
                            observed_ip: observed,
                        },
                    };
                    state.telemetry.message = Some("Detected exit IP drift before failover; frozen".to_owned());
                    return Ok(None);
                }
            }
            return Ok(Some((idx, path.clone())));
        }
        Ok(None)
    }

    pub(crate) fn bump_revision(&self) {
        let next = self.change_tx.borrow().wrapping_add(1);
        let _ = self.change_tx.send(next);
    }
}

fn active_target_url(probe: &ProbeSettings, idx: usize) -> String {
    probe
        .targets
        .get(idx)
        .or_else(|| probe.targets.first())
        .cloned()
        .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned())
}
