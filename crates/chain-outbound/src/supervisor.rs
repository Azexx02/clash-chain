use crate::budget::ExitRankerState;
use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::telemetry::{ExitRuntimeState, ExitTelemetry, FreezeReason, PathOrigin};
use futures::stream::{self, StreamExt as _};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const PATH_BACKOFF_SECS: [u64; 3] = [300, 900, 1800];
const ENTRY_BREAKER_SECS: u64 = 900;
const PERIODIC_REOPT_INTERVAL: Duration = Duration::from_secs(900);

#[derive(Debug, Clone)]
pub(crate) struct PathBreaker {
    pub strikes: u32,
    pub until_ts: u64,
}

#[derive(Debug)]
pub(crate) struct ExitGuardState {
    pub info: CompiledExitInfo,
    pub active_path_idx: usize,
    pub target_idx: usize,
    pub last_failover_ts: Option<u64>,
    pub primary_recovery_streak: u32,
    pub telemetry: ExitTelemetry,
    pub path_breakers: HashMap<String, PathBreaker>,
    pub entry_breakers: HashMap<String, u64>,
    pub ranker: ExitRankerState,
    pub prev_passive: Option<(String, u64, u64)>,
    pub last_active_rtt_ts: Option<u64>,
    pub last_standby_check_ts: Option<u64>,
}

impl ExitGuardState {
    pub(crate) fn new(info: CompiledExitInfo, is_active: bool, baseline_ip: Option<String>) -> Self {
        let mut telemetry = ExitTelemetry::dormant(info.exit_id.clone());
        telemetry.baseline_exit_ip = baseline_ip;
        if !info.healthy {
            telemetry.state = ExitRuntimeState::Frozen {
                reason: FreezeReason::ExitNodeMissing,
            };
            telemetry.message = Some("Fixed exit node missing or no valid path".to_owned());
        } else if info.paused {
            telemetry.state = ExitRuntimeState::Paused;
        } else if is_active {
            telemetry.state = ExitRuntimeState::ColdStart;
        }
        if let Some(first) = info.paths.first() {
            apply_active_path_meta(&mut telemetry, first);
        }
        Self {
            info,
            active_path_idx: 0,
            target_idx: 0,
            last_failover_ts: None,
            primary_recovery_streak: 0,
            telemetry,
            path_breakers: HashMap::new(),
            entry_breakers: HashMap::new(),
            ranker: ExitRankerState::default(),
            prev_passive: None,
            last_active_rtt_ts: None,
            last_standby_check_ts: None,
        }
    }

    pub(crate) fn active_path(&self) -> Option<&CompiledPath> {
        self.info.paths.get(self.active_path_idx)
    }
}

pub struct GuardSupervisor {
    cancel: Mutex<Option<CancellationToken>>,
}

impl Default for GuardSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl GuardSupervisor {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cancel: Mutex::const_new(None),
        }
    }

    pub async fn restart<G: MihomoGateway + 'static, C: Clock + 'static>(
        &self,
        engine: Arc<ExitGuardEngine<G, C>>,
        active_exit_ids: &BTreeSet<String>,
        interval_secs: u64,
    ) {
        let token = CancellationToken::new();
        self.restart_with_token(engine, active_exit_ids, interval_secs, token)
            .await;
    }

    pub async fn restart_with_token<G: MihomoGateway + 'static, C: Clock + 'static>(
        &self,
        engine: Arc<ExitGuardEngine<G, C>>,
        active_exit_ids: &BTreeSet<String>,
        interval_secs: u64,
        token: CancellationToken,
    ) {
        self.stop().await;
        *self.cancel.lock().await = Some(token.clone());

        let rank_interval = Duration::from_secs(interval_secs.max(5));
        let liveness_interval = Duration::from_secs((interval_secs / 3).clamp(5, 15));
        let fast_confirm_delay = Duration::from_secs(2).min(liveness_interval);
        let coordinator_engine = Arc::clone(&engine);
        let coordinator_token = token.child_token();
        tokio::spawn(async move {
            let mut last_rank = tokio::time::Instant::now();
            let mut last_reopt = tokio::time::Instant::now();
            let mut last_standby_sweep = tokio::time::Instant::now();
            let mut next_sleep = Duration::from_secs(2).min(liveness_interval);
            loop {
                tokio::select! {
                    () = coordinator_token.cancelled() => return,
                    () = tokio::time::sleep(next_sleep) => {
                        let active_now: Vec<String> = coordinator_engine.refresh_dynamic_active_set().await.into_iter().collect();
                        let do_rank = last_rank.elapsed() >= rank_interval;
                        if do_rank {
                            last_rank = tokio::time::Instant::now();
                        }
                        let do_reopt = last_reopt.elapsed() >= PERIODIC_REOPT_INTERVAL;
                        if do_reopt {
                            last_reopt = tokio::time::Instant::now();
                        }
                        // Fast liveness track: probe active exits concurrently without waiting for slow quality jobs.
                        let pending: Vec<bool> = stream::iter(active_now.iter().cloned())
                            .map(|exit_id| {
                                let eng = Arc::clone(&coordinator_engine);
                                async move {
                                    let _ = eng.tick_exit(&exit_id).await;
                                    eng.has_pending_failure(&exit_id).await
                                }
                            })
                            .buffer_unordered(8)
                            .collect()
                            .await;
                        let any_pending_failure = pending.into_iter().any(|p| p);

                        for exit_id in active_now {
                            let need_rank = do_rank || coordinator_engine.needs_immediate_rank(&exit_id).await;
                            if need_rank || do_reopt {
                                spawn_quality_worker(
                                    Arc::clone(&coordinator_engine),
                                    exit_id,
                                    need_rank,
                                    do_reopt,
                                    coordinator_token.child_token(),
                                )
                                .await;
                            }
                        }

                        if last_standby_sweep.elapsed() >= Duration::from_secs(60) {
                            last_standby_sweep = tokio::time::Instant::now();
                            let standby_ids = coordinator_engine.standby_exit_ids().await;
                            stream::iter(standby_ids)
                                .map(|exit_id| {
                                    let eng = Arc::clone(&coordinator_engine);
                                    async move {
                                        let _ = eng.tick_standby_exit(&exit_id).await;
                                    }
                                })
                                .buffer_unordered(2)
                                .collect::<Vec<()>>()
                                .await;
                        }

                        next_sleep = if any_pending_failure {
                            fast_confirm_delay
                        } else {
                            liveness_interval
                        };
                    }
                }
            }
        });
        let _ = active_exit_ids;
    }

    pub async fn stop(&self) {
        let prev = self.cancel.lock().await.take();
        if let Some(prev) = prev {
            prev.cancel();
        }
    }
}

async fn spawn_quality_worker<G: MihomoGateway + 'static, C: Clock + 'static>(
    engine: Arc<ExitGuardEngine<G, C>>,
    exit_id: String,
    do_rank: bool,
    do_reopt: bool,
    token: CancellationToken,
) {
    let flag = engine.in_flight_quality.read().await.get(&exit_id).cloned();
    let Some(flag) = flag else {
        return;
    };
    if flag
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    tokio::spawn(async move {
        struct ResetFlag(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for ResetFlag {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _guard = ResetFlag(flag);
        if do_rank && !token.is_cancelled() {
            let _ = engine.rank_tick_exit(&exit_id).await;
        }
        if do_reopt && !token.is_cancelled() {
            let _ = engine.reoptimize_exit_rtt(&exit_id, &token).await;
        }
    });
}

pub(crate) fn trip_breakers(state: &mut ExitGuardState, active: &CompiledPath, now: u64) {
    let strikes = state
        .path_breakers
        .get(&active.path_id)
        .map_or(1, |b| b.strikes.saturating_add(1));
    let backoff_idx = usize::try_from(strikes.saturating_sub(1)).unwrap_or(PATH_BACKOFF_SECS.len() - 1);
    let backoff = PATH_BACKOFF_SECS[backoff_idx.min(PATH_BACKOFF_SECS.len() - 1)];
    state.path_breakers.insert(
        active.path_id.clone(),
        PathBreaker {
            strikes,
            until_ts: now.saturating_add(backoff),
        },
    );

    let broken_on_entry = state
        .info
        .paths
        .iter()
        .filter(|p| p.entry_domain == active.entry_domain)
        .filter(|p| state.path_breakers.get(&p.path_id).is_some_and(|b| b.until_ts > now))
        .count();
    if broken_on_entry >= 2 {
        state
            .entry_breakers
            .insert(active.entry_domain.clone(), now.saturating_add(ENTRY_BREAKER_SECS));
    }

    state.telemetry.broken_paths = state
        .path_breakers
        .iter()
        .filter(|(_, b)| b.until_ts > now)
        .map(|(id, _)| id.clone())
        .collect();
}

pub(crate) fn is_path_broken(state: &ExitGuardState, path: &CompiledPath, now: u64) -> bool {
    let path_tripped = state.path_breakers.get(&path.path_id).is_some_and(|b| b.until_ts > now);
    let entry_tripped = state
        .entry_breakers
        .get(&path.entry_domain)
        .is_some_and(|&until| until > now);
    path_tripped || entry_tripped
}

pub(crate) fn apply_active_path_meta(telemetry: &mut ExitTelemetry, path: &CompiledPath) {
    telemetry.active_path_id = Some(path.path_id.clone());
    telemetry.active_path_obj = Some(path.obj_name.clone());
    telemetry.active_origin = Some(path.origin);
    telemetry.active_hops = path.hops.iter().map(|h| h.display_name.clone()).collect();
}

pub(crate) fn is_manual_degraded(paths: &[CompiledPath], active: &CompiledPath) -> bool {
    active.origin != PathOrigin::ManualPrimary && paths.iter().any(|p| p.origin == PathOrigin::ManualPrimary)
}

pub(crate) fn running_state(path: &CompiledPath, degraded: bool) -> ExitRuntimeState {
    match path.origin {
        PathOrigin::ManualPrimary | PathOrigin::ManualBackup => ExitRuntimeState::ManualRunning {
            active_path_obj: path.obj_name.clone(),
            degraded,
        },
        PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct => ExitRuntimeState::AutoSteady {
            active_path_obj: path.obj_name.clone(),
        },
    }
}
