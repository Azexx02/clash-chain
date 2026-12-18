use crate::budget::BudgetLedger;
use crate::compiler::CompilationOutput;
use crate::error::ChainError;
pub use crate::gateway::{Clock, MihomoGateway, SystemClock};
use crate::guard_hints::{apply_passive_signal_state, bump_degrade_wakeup};
use crate::history::HistoryStore;
use crate::history_filter::{PassiveTrafficSignal, evaluate_passive_signal};
use crate::model::ProbeSettings;
use crate::state_sync::{PreservedExitRuntime, apply_preserved_state};
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_manual_degraded, running_state};
use crate::telemetry::{ExitRuntimeState, ExitTelemetry, FreezeReason, PathOrigin};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::sync::{Mutex, RwLock, watch};

const MAX_FAILURE_THRESHOLD: u32 = 2;
pub(crate) const PROBE_TIMEOUT_MS: u32 = 5_000;

pub struct ExitGuardEngine<G, C = SystemClock> {
    pub(crate) gateway: Arc<G>,
    pub(crate) clock: Arc<C>,
    pub(crate) probe: RwLock<ProbeSettings>,
    pub(crate) static_active_exit_ids: RwLock<BTreeSet<String>>,
    pub(crate) active_exit_ids: RwLock<BTreeSet<String>>,
    pub(crate) inspected_exit_id: RwLock<Option<String>>,
    pub(crate) exits: RwLock<HashMap<String, Arc<Mutex<ExitGuardState>>>>,
    pub(crate) baselines: RwLock<HashMap<String, String>>,
    pub(crate) verified_ip_cache: RwLock<HashMap<(String, String), (String, u64)>>,
    pub(crate) recent_rtt_cache: RwLock<HashMap<(String, String), (u32, u64)>>,
    pub(crate) relay_ingress_rtt: RwLock<HashMap<(String, String), u32>>,
    pub(crate) in_flight_quality: RwLock<HashMap<String, Arc<AtomicBool>>>,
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
            inspected_exit_id: RwLock::new(None),
            exits: RwLock::new(HashMap::new()),
            baselines: RwLock::new(HashMap::new()),
            verified_ip_cache: RwLock::new(HashMap::new()),
            recent_rtt_cache: RwLock::new(HashMap::new()),
            relay_ingress_rtt: RwLock::new(HashMap::new()),
            in_flight_quality: RwLock::new(HashMap::new()),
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

    pub async fn set_inspected_exit_id(&self, exit_id: Option<String>) {
        *self.inspected_exit_id.write().await = exit_id;
        self.refresh_dynamic_active_set().await;
    }

    pub async fn sync_compilation(&self, compilation: &CompilationOutput, probe: ProbeSettings) {
        *self.probe.write().await = probe;
        *self.static_active_exit_ids.write().await = compilation.active_exit_ids.clone();
        *self.active_exit_ids.write().await = compilation.active_exit_ids.clone();

        let prev_handles: Vec<(String, Arc<Mutex<ExitGuardState>>)> = {
            let mut guard = self.exits.write().await;
            guard.drain().collect()
        };
        let mut preserved = HashMap::with_capacity(prev_handles.len());
        for (exit_id, lock) in prev_handles {
            match Arc::try_unwrap(lock) {
                Ok(mutex) => {
                    preserved.insert(exit_id, PreservedExitRuntime::capture(mutex.into_inner()));
                }
                Err(lock) => {
                    let guard = lock.lock().await;
                    preserved.insert(exit_id, PreservedExitRuntime::snapshot(&guard));
                }
            }
        }

        let (now, baselines, mut next, mut inflight) = (
            self.clock.now_unix_secs(),
            self.baselines.read().await.clone(),
            HashMap::new(),
            HashMap::new(),
        );
        for (exit_id, info) in &compilation.compiled_exits {
            let is_active = compilation.active_exit_ids.contains(exit_id);
            inflight.insert(exit_id.clone(), Arc::new(AtomicBool::new(false)));
            let mut state = ExitGuardState::new(info.clone(), is_active, baselines.get(exit_id).cloned());
            if !is_active || !info.healthy || info.paused {
                next.insert(exit_id.clone(), Arc::new(Mutex::new(state)));
                continue;
            }
            if !preserved
                .remove(exit_id)
                .is_some_and(|prev| apply_preserved_state(&mut state, prev, now))
            {
                let idx = self.pick_cold_start_path_idx(info).await;
                if idx > 0 && idx < state.info.paths.len() {
                    state.active_path_idx = idx;
                    apply_active_path_meta(&mut state.telemetry, &state.info.paths[idx]);
                }
            }
            next.insert(exit_id.clone(), Arc::new(Mutex::new(state)));
        }
        *self.exits.write().await = next;
        *self.in_flight_quality.write().await = inflight;
        self.verified_ip_cache.write().await.clear();
        self.recent_rtt_cache.write().await.clear();
        self.bump_revision();
    }

    pub async fn has_pending_failure(&self, exit_id: &str) -> bool {
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return false;
        };
        lock.lock().await.telemetry.consecutive_failures > 0
    }

    pub async fn needs_immediate_rank(&self, exit_id: &str) -> bool {
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return false;
        };
        let now = self.clock.now_unix_secs();
        let state = lock.lock().await;
        if !state.info.healthy || state.info.paused || matches!(state.telemetry.state, ExitRuntimeState::Frozen { .. })
        {
            return false;
        }
        if state
            .active_path()
            .is_some_and(|p| p.origin == PathOrigin::ManualPrimary)
        {
            return false;
        }
        (state.ranker.next_rank_ts > 0 && now >= state.ranker.next_rank_ts)
            || (state.ranker.next_rank_ts == 0
                && state.ranker.histories.is_empty()
                && state.last_active_rtt_ts.is_some())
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

    pub async fn tick_exit(&self, exit_id: &str) -> Result<(), ChainError> {
        let is_active = self.active_exit_ids.read().await.contains(exit_id);
        let Some(lock) = self.exits.read().await.get(exit_id).cloned() else {
            return Ok(());
        };
        let probe = self.probe.read().await.clone();
        if !probe.enabled || !is_active {
            return Ok(());
        }

        let now = self.clock.now_unix_secs();
        let Some((active, target_url, need_baseline, prev_rtt)) = self.snapshot_tick_target(&lock, &probe, now).await
        else {
            return Ok(());
        };

        if let Some(traffic) = self.gateway.observe_path_traffic(&active.obj_name).await {
            let sig = {
                let mut state = lock.lock().await;
                let s = evaluate_passive_signal(&mut state, &active, &traffic, now);
                apply_passive_signal_state(&mut state, &active, s, now);
                drop(state);
                s
            };
            if matches!(sig, PassiveTrafficSignal::ActiveHealthy { .. }) {
                self.try_recover_manual_primary_unlocked(&lock, &probe, &target_url, now)
                    .await?;
                self.bump_revision();
                return Ok(());
            }
        }

        match self
            .gateway
            .delay_proxy(&active.obj_name, &target_url, PROBE_TIMEOUT_MS)
            .await
        {
            Ok(rtt) => {
                self.handle_tick_success(
                    &lock,
                    exit_id,
                    &active,
                    &probe,
                    &target_url,
                    rtt,
                    need_baseline,
                    prev_rtt,
                    now,
                )
                .await?
            }
            Err(_) => {
                let hard_fail = {
                    let mut state = lock.lock().await;
                    state.telemetry.consecutive_failures += 1;
                    if state.telemetry.consecutive_failures < MAX_FAILURE_THRESHOLD {
                        state.telemetry.message = Some("Probe timed out once; awaiting confirmation".to_owned());
                        false
                    } else {
                        true
                    }
                };
                if hard_fail {
                    self.handle_hard_failure_unlocked(&lock, &active, &probe, now).await?;
                }
            }
        }
        self.bump_revision();
        Ok(())
    }

    async fn snapshot_tick_target(
        &self,
        lock: &Arc<Mutex<ExitGuardState>>,
        probe: &ProbeSettings,
        now: u64,
    ) -> Option<(crate::dag::CompiledPath, String, bool, Option<u32>)> {
        let mut state = lock.lock().await;
        let frozen = matches!(
            state.telemetry.state,
            ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift { .. } | FreezeReason::ExitNodeMissing
            }
        );
        if !state.info.healthy || state.info.paused || frozen {
            return None;
        }
        let active = state.active_path()?.clone();
        state.telemetry.last_check_ts = Some(now);
        let target_url = active_target_url(probe, state.target_idx);
        let need_baseline = state.telemetry.baseline_exit_ip.is_none();
        let prev_rtt = state.telemetry.last_rtt_ms;
        drop(state);
        Some((active, target_url, need_baseline, prev_rtt))
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_tick_success(
        &self,
        lock: &Arc<Mutex<ExitGuardState>>,
        exit_id: &str,
        active: &crate::dag::CompiledPath,
        probe: &ProbeSettings,
        target_url: &str,
        rtt: u32,
        need_baseline: bool,
        prev_rtt: Option<u32>,
        now: u64,
    ) -> Result<(), ChainError> {
        self.cache_recent_rtt(exit_id, &active.obj_name, rtt).await;
        let fetched_baseline = if need_baseline {
            self.gateway
                .fetch_exit_ip(&active.obj_name, &probe.ip_echo_url)
                .await
                .ok()
        } else {
            None
        };
        if let Some(ip) = &fetched_baseline {
            self.baselines.write().await.insert(exit_id.to_owned(), ip.clone());
            self.cache_verified_ip(exit_id, &active.obj_name, ip).await;
        }
        let mut state = lock.lock().await;
        state.last_active_rtt_ts = Some(now);
        state.telemetry.consecutive_failures = 0;
        state.telemetry.last_rtt_ms = Some(rtt);
        state.telemetry.message = None;
        if let Some(ip) = fetched_baseline {
            state.telemetry.baseline_exit_ip = Some(ip.clone());
            state.telemetry.observed_exit_ip = Some(ip);
        }
        let degraded_rtt = prev_rtt.is_some_and(|b| rtt > b.saturating_mul(22) / 10 && rtt > b.saturating_add(120));
        if degraded_rtt && active.origin != PathOrigin::ManualPrimary {
            bump_degrade_wakeup(&mut state, now);
        } else {
            state.ranker.passive_degrade_streak = 0;
        }
        state.telemetry.state = running_state(active, is_manual_degraded(&state.info.paths, active));
        drop(state);
        self.try_recover_manual_primary_unlocked(lock, probe, target_url, now)
            .await
    }

    pub(crate) fn bump_revision(&self) {
        let next = self.change_tx.borrow().wrapping_add(1);
        let _ = self.change_tx.send(next);
    }
}

pub(crate) fn active_target_url(probe: &ProbeSettings, idx: usize) -> String {
    let url = probe.targets.get(idx).or_else(|| probe.targets.first());
    url.map_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned(), Clone::clone)
}
