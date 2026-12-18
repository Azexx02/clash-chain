use crate::budget::ExitRankerState;
use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::history::TimeSlot;
use crate::pool_slots::is_loopback_path;
use crate::supervisor::{
    ExitGuardState, PathBreaker, apply_active_path_meta, is_manual_degraded, is_path_broken, running_state,
};
use crate::telemetry::{ExitRuntimeState, FreezeReason, PathOrigin};
use std::collections::HashMap;

#[derive(Debug)]
pub(crate) struct PreservedExitRuntime {
    pub active_path_id: Option<String>,
    pub last_rtt_ms: Option<u32>,
    pub last_active_rtt_ts: Option<u64>,
    pub last_throughput_kbps: Option<u32>,
    pub observed_exit_ip: Option<String>,
    pub last_check_ts: Option<u64>,
    pub last_standby_check_ts: Option<u64>,
    pub active_time_slot: Option<TimeSlot>,
    pub state: ExitRuntimeState,
    pub target_idx: usize,
    pub last_failover_ts: Option<u64>,
    pub primary_recovery_streak: u32,
    pub path_breakers: HashMap<String, PathBreaker>,
    pub entry_breakers: HashMap<String, u64>,
    pub ranker: ExitRankerState,
}

impl PreservedExitRuntime {
    pub(crate) fn snapshot(guard: &ExitGuardState) -> Self {
        Self {
            active_path_id: guard.telemetry.active_path_id.clone(),
            last_rtt_ms: guard.telemetry.last_rtt_ms,
            last_active_rtt_ts: guard.last_active_rtt_ts,
            last_throughput_kbps: guard.telemetry.last_throughput_kbps,
            observed_exit_ip: guard.telemetry.observed_exit_ip.clone(),
            last_check_ts: guard.telemetry.last_check_ts,
            last_standby_check_ts: guard.last_standby_check_ts,
            active_time_slot: guard.telemetry.active_time_slot,
            state: guard.telemetry.state.clone(),
            target_idx: guard.target_idx,
            last_failover_ts: guard.last_failover_ts,
            primary_recovery_streak: guard.primary_recovery_streak,
            path_breakers: guard.path_breakers.clone(),
            entry_breakers: guard.entry_breakers.clone(),
            ranker: guard.ranker.clone(),
        }
    }

    pub(crate) fn capture(guard: ExitGuardState) -> Self {
        Self {
            active_path_id: guard.telemetry.active_path_id,
            last_rtt_ms: guard.telemetry.last_rtt_ms,
            last_active_rtt_ts: guard.last_active_rtt_ts,
            last_throughput_kbps: guard.telemetry.last_throughput_kbps,
            observed_exit_ip: guard.telemetry.observed_exit_ip,
            last_check_ts: guard.telemetry.last_check_ts,
            last_standby_check_ts: guard.last_standby_check_ts,
            active_time_slot: guard.telemetry.active_time_slot,
            state: guard.telemetry.state,
            target_idx: guard.target_idx,
            last_failover_ts: guard.last_failover_ts,
            primary_recovery_streak: guard.primary_recovery_streak,
            path_breakers: guard.path_breakers,
            entry_breakers: guard.entry_breakers,
            ranker: guard.ranker,
        }
    }
}

pub(crate) fn highest_manual_origin(paths: &[CompiledPath], state: &ExitGuardState, now: u64) -> Option<PathOrigin> {
    if paths
        .iter()
        .any(|p| p.origin == PathOrigin::ManualPrimary && !is_path_broken(state, p, now))
    {
        return Some(PathOrigin::ManualPrimary);
    }
    if paths
        .iter()
        .any(|p| p.origin == PathOrigin::ManualBackup && !is_path_broken(state, p, now))
    {
        return Some(PathOrigin::ManualBackup);
    }
    None
}

pub(crate) fn can_preserve_active_path(
    info: &CompiledExitInfo,
    prev_path: &CompiledPath,
    state: &ExitGuardState,
    now: u64,
) -> bool {
    if is_path_broken(state, prev_path, now) {
        return false;
    }
    match highest_manual_origin(&info.paths, state, now) {
        Some(PathOrigin::ManualPrimary) => {
            prev_path.origin == PathOrigin::ManualPrimary
                || matches!(
                    prev_path.origin,
                    PathOrigin::ManualBackup | PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct
                ) && is_ip_drift_or_verified(state)
        }
        Some(PathOrigin::ManualBackup) => {
            matches!(prev_path.origin, PathOrigin::ManualPrimary | PathOrigin::ManualBackup)
        }
        _ => true,
    }
}

const fn is_ip_drift_or_verified(state: &ExitGuardState) -> bool {
    matches!(
        state.telemetry.state,
        ExitRuntimeState::ManualRunning { degraded: true, .. }
            | ExitRuntimeState::DegradedGuard { .. }
            | ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift { .. }
            }
    )
}

pub(crate) fn apply_preserved_state(state: &mut ExitGuardState, prev: PreservedExitRuntime, now: u64) -> bool {
    state.target_idx = prev.target_idx;
    state.last_failover_ts = prev.last_failover_ts;
    state.primary_recovery_streak = prev.primary_recovery_streak;
    state.path_breakers = prev.path_breakers;
    state.entry_breakers = prev.entry_breakers;
    state.ranker = prev.ranker;
    state.last_standby_check_ts = prev.last_standby_check_ts;
    state.telemetry.active_time_slot = prev.active_time_slot;

    let Some(prev_id) = prev.active_path_id else {
        return false;
    };
    let was_verified_or_active = prev.last_rtt_ms.is_some()
        || !matches!(
            prev.state,
            ExitRuntimeState::Dormant | ExitRuntimeState::ColdStart | ExitRuntimeState::Paused
        );
    if !was_verified_or_active {
        return false;
    }
    let Some(prev_idx) = state.info.paths.iter().position(|p| p.path_id == prev_id) else {
        return false;
    };
    let path = state.info.paths[prev_idx].clone();
    state.telemetry.last_rtt_ms = prev.last_rtt_ms;
    state.last_active_rtt_ts = prev.last_active_rtt_ts;
    state.telemetry.last_throughput_kbps = prev.last_throughput_kbps;
    state.telemetry.observed_exit_ip = prev.observed_exit_ip;
    state.telemetry.last_check_ts = prev.last_check_ts;
    if matches!(
        prev.state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. }
        }
    ) && state.telemetry.baseline_exit_ip.is_some()
    {
        state.active_path_idx = prev_idx;
        apply_active_path_meta(&mut state.telemetry, &path);
        state.telemetry.state = prev.state;
        return true;
    }

    state.telemetry.state = prev.state;
    if !can_preserve_active_path(&state.info, &path, state, now) {
        return false;
    }

    state.active_path_idx = prev_idx;
    apply_active_path_meta(&mut state.telemetry, &path);
    state.telemetry.state = running_state(&path, is_manual_degraded(&state.info.paths, &path));
    state.telemetry.broken_paths = state
        .path_breakers
        .iter()
        .filter(|(_, b)| b.until_ts > now)
        .map(|(id, _)| id.clone())
        .collect();
    true
}

pub(crate) fn collect_cold_start_candidate_ids(info: &CompiledExitInfo) -> (Vec<String>, usize) {
    let has_primary = info.paths.iter().any(|p| p.origin == PathOrigin::ManualPrimary);
    let has_backup = info.paths.iter().any(|p| p.origin == PathOrigin::ManualBackup);
    let eligible: Vec<(usize, String)> = info
        .paths
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            if has_primary {
                p.origin == PathOrigin::ManualPrimary
            } else if has_backup {
                p.origin == PathOrigin::ManualBackup
            } else {
                true
            }
        })
        .map(|(idx, p)| (idx, p.path_id.clone()))
        .collect();
    let default_idx = eligible.first().map_or(0, |(idx, _)| *idx);
    (eligible.into_iter().map(|(_, id)| id).collect(), default_idx)
}

pub(crate) fn collect_initial_probe_tiers(paths: &[CompiledPath], strict_manual_only: bool) -> Vec<Vec<usize>> {
    let (mut tier0, mut tier1, mut tier2) = (Vec::new(), Vec::new(), Vec::new());
    for (idx, path) in paths.iter().enumerate() {
        match path.origin {
            PathOrigin::ManualPrimary => tier0.push(idx),
            PathOrigin::ManualBackup => tier1.push(idx),
            PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct => tier2.push(idx),
        }
    }
    let has_manual = !tier0.is_empty() || !tier1.is_empty();
    let mut tiers = Vec::new();
    if !tier0.is_empty() {
        tiers.push(tier0);
    }
    if !tier1.is_empty() {
        tiers.push(tier1);
    }
    if !(strict_manual_only && has_manual) && !tier2.is_empty() {
        tiers.push(tier2);
    }
    tiers
}

pub(crate) struct ProbeCandidate {
    pub idx: usize,
    pub obj_name: String,
    pub hops_len: usize,
    pub first_hop: Option<(String, String)>,
}

pub(crate) fn collect_phase_a_candidates(paths: &[CompiledPath], tier_indices: &[usize]) -> Vec<ProbeCandidate> {
    let one_hop_indices: Vec<usize> = tier_indices
        .iter()
        .copied()
        .filter(|&idx| paths.get(idx).is_some_and(|p| p.hops.len() <= 1))
        .collect();
    let has_non_loopback = one_hop_indices
        .iter()
        .any(|&idx| paths.get(idx).is_some_and(|p| !is_loopback_path(p)));
    one_hop_indices
        .into_iter()
        .filter_map(|idx| {
            let path = paths.get(idx)?;
            if has_non_loopback && is_loopback_path(path) {
                return None;
            }
            Some(ProbeCandidate {
                idx,
                obj_name: path.obj_name.clone(),
                hops_len: path.hops.len(),
                first_hop: path.hops.first().map(|h| (h.source_id.clone(), h.fingerprint.clone())),
            })
        })
        .collect()
}

pub(crate) fn ordered_failover_indices(
    paths: &[CompiledPath],
    active_idx: usize,
    strict_manual_only: bool,
) -> Vec<usize> {
    let mut manual_primary = Vec::new();
    let mut manual_backup = Vec::new();
    let mut auto_paths = Vec::new();
    let mut direct_paths = Vec::new();
    for (idx, path) in paths.iter().enumerate() {
        if idx == active_idx {
            continue;
        }
        match path.origin {
            PathOrigin::ManualPrimary => manual_primary.push(idx),
            PathOrigin::ManualBackup => manual_backup.push(idx),
            PathOrigin::Auto1Hop | PathOrigin::Auto2Hop => auto_paths.push(idx),
            PathOrigin::Direct => direct_paths.push(idx),
        }
    }
    let has_manual = paths
        .iter()
        .any(|p| matches!(p.origin, PathOrigin::ManualPrimary | PathOrigin::ManualBackup));
    let mut out = Vec::with_capacity(paths.len());
    out.extend(manual_primary);
    out.extend(manual_backup);
    if !(strict_manual_only && has_manual) {
        out.extend(auto_paths);
        out.extend(direct_paths);
    }
    out
}

pub(crate) fn select_failback_target(state: &ExitGuardState, now: u64) -> Option<(usize, CompiledPath, bool)> {
    if let Some(primary) = state.info.paths.first()
        && primary.origin == PathOrigin::ManualPrimary
    {
        if state.active_path_idx == 0 || is_path_broken(state, primary, now) {
            return None;
        }
        return Some((0, primary.clone(), true));
    }
    let active = state.active_path()?;
    if !matches!(
        active.origin,
        PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct
    ) {
        return None;
    }
    state
        .info
        .paths
        .iter()
        .enumerate()
        .find(|(_, p)| p.origin == PathOrigin::ManualBackup && !is_path_broken(state, p, now))
        .map(|(idx, p)| (idx, p.clone(), false))
}
