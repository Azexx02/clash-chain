use crate::budget::ExitRankerState;
use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::guard::ExitGuardEngine;
use crate::guard::{Clock, MihomoGateway};
use crate::model::ProbeSettings;
use crate::telemetry::{ExitRuntimeState, ExitTelemetry, FreezeReason, PathOrigin};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const PATH_BACKOFF_SECS: [u64; 3] = [300, 900, 1800];
const ENTRY_BREAKER_SECS: u64 = 900;
const PROBE_TIMEOUT_MS: u32 = 5_000;
const PERIODIC_REOPT_INTERVAL: Duration = Duration::from_secs(900);
pub(crate) const FAILBACK_COOLDOWN_SECS: u64 = 600;
pub(crate) const FAILBACK_RECOVERY_STREAK: u32 = 3;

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
        let coordinator_engine = Arc::clone(&engine);
        let coordinator_token = token.child_token();
        tokio::spawn(async move {
            let mut last_reopt = tokio::time::Instant::now();
            loop {
                tokio::select! {
                    () = coordinator_token.cancelled() => return,
                    () = tokio::time::sleep(Duration::from_secs(delay_secs)) => {
                        let active_now = coordinator_engine.refresh_dynamic_active_set().await;
                        let do_reopt = last_reopt.elapsed() >= PERIODIC_REOPT_INTERVAL;
                        if do_reopt {
                            last_reopt = tokio::time::Instant::now();
                        }
                        for exit_id in active_now {
                            let _ = coordinator_engine.tick_exit(&exit_id).await;
                            let _ = coordinator_engine.rank_tick_exit(&exit_id).await;
                            if do_reopt {
                                let _ = coordinator_engine.reoptimize_exit_rtt(&exit_id, &coordinator_token).await;
                            }
                        }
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

pub(crate) async fn diagnose_distinct_entry_fault<G: MihomoGateway>(
    gateway: &G,
    relay_probes: &[(String, String)],
    target_url: &str,
) -> FreezeReason {
    let mut probed_domains = HashSet::new();
    let mut probed_count = 0usize;
    for (domain, proxy_name) in relay_probes {
        if !probed_domains.insert(domain.as_str()) {
            continue;
        }
        probed_count += 1;
        if gateway
            .delay_proxy(proxy_name, target_url, PROBE_TIMEOUT_MS)
            .await
            .is_ok()
        {
            return FreezeReason::ExitUnreachable;
        }
        if probed_count >= 2 {
            break;
        }
    }
    FreezeReason::NetworkOrRelayDown
}

pub(crate) async fn try_recover_manual_primary<G: MihomoGateway>(
    gateway: &G,
    state: &mut ExitGuardState,
    probe: &ProbeSettings,
    target_url: &str,
    now: u64,
) -> Result<(), ChainError> {
    if state.active_path_idx == 0 {
        return Ok(());
    }
    let Some(primary) = state.info.paths.first().cloned() else {
        return Ok(());
    };
    if primary.origin != PathOrigin::ManualPrimary {
        return Ok(());
    }
    let cooldown_until = state
        .last_failover_ts
        .unwrap_or(0)
        .saturating_add(FAILBACK_COOLDOWN_SECS);
    if now < cooldown_until || is_path_broken(state, &primary, now) {
        return Ok(());
    }

    if gateway
        .delay_proxy(&primary.obj_name, target_url, PROBE_TIMEOUT_MS)
        .await
        .is_err()
    {
        state.primary_recovery_streak = 0;
        trip_breakers(state, &primary, now);
        return Ok(());
    }

    state.primary_recovery_streak = state.primary_recovery_streak.saturating_add(1);
    if state.primary_recovery_streak < FAILBACK_RECOVERY_STREAK {
        return Ok(());
    }

    if let Some(baseline) = &state.telemetry.baseline_exit_ip {
        let Ok(observed) = gateway.fetch_exit_ip(&primary.obj_name, &probe.ip_echo_url).await else {
            state.primary_recovery_streak = 0;
            return Ok(());
        };
        state.telemetry.observed_exit_ip = Some(observed.clone());
        if observed != *baseline {
            state.primary_recovery_streak = 0;
            state.telemetry.state = ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift {
                    baseline_ip: baseline.clone(),
                    observed_ip: observed,
                },
            };
            state.telemetry.message = Some("Detected exit IP drift during manual failback; frozen".to_owned());
            return Ok(());
        }
    }

    gateway
        .select_group_proxy(&state.info.selector_group, &primary.obj_name)
        .await?;
    state.active_path_idx = 0;
    state.primary_recovery_streak = 0;
    apply_active_path_meta(&mut state.telemetry, &primary);
    state.telemetry.state = ExitRuntimeState::ManualRunning {
        active_path_obj: primary.obj_name,
        degraded: false,
    };
    state.telemetry.message = Some("Manual primary path recovered (3 consecutive checks); switched back".to_owned());
    Ok(())
}
