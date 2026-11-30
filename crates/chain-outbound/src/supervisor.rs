use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::guard::ExitGuardEngine;
use crate::guard::{Clock, MihomoGateway};
use crate::telemetry::{ExitRuntimeState, ExitTelemetry, FreezeReason, PathOrigin};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const PATH_BACKOFF_SECS: [u64; 3] = [300, 900, 1800];
const ENTRY_BREAKER_SECS: u64 = 900;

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
    pub telemetry: ExitTelemetry,
    pub path_breakers: HashMap<String, PathBreaker>,
    pub entry_breakers: HashMap<String, u64>,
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
            telemetry,
            path_breakers: HashMap::new(),
            entry_breakers: HashMap::new(),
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

        let delay_secs = interval_secs.max(5);
        for exit_id in active_exit_ids {
            let exit_id = exit_id.clone();
            let engine = Arc::clone(&engine);
            let child_token = token.child_token();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        () = child_token.cancelled() => return,
                        () = tokio::time::sleep(Duration::from_secs(delay_secs)) => {
                            let _ = engine.tick_exit(&exit_id).await;
                        }
                    }
                }
            });
        }
    }

    pub async fn stop(&self) {
        let prev = self.cancel.lock().await.take();
        if let Some(prev) = prev {
            prev.cancel();
        }
    }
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
