use crate::cluster::{PathClusterKey, path_cluster_key};
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::supervisor::{ExitGuardState, apply_active_path_meta, is_manual_degraded, trip_breakers};
use crate::telemetry::{ExitRuntimeState, FreezeReason, PathOrigin};
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::Mutex;

pub(crate) const FAILOVER_WAVE1_SIZE: usize = 12;
pub(crate) const FAILOVER_SWEEP_BATCH: usize = 16;
pub(crate) const FAILOVER_WAVE1_TIMEOUT_MS: u32 = 2_500;
pub(crate) const FAILOVER_SWEEP_TIMEOUT_MS: u32 = 3_500;
pub(crate) const FAILOVER_CLUSTER_FAIL_LIMIT: u8 = 2;
pub(crate) const FAILOVER_CONCURRENCY: usize = 8;

pub(crate) struct WaveProbeContext<'a> {
    pub exit_id: &'a str,
    pub selector_group: &'a str,
    pub lock: &'a Arc<Mutex<ExitGuardState>>,
    pub probe_url: &'a str,
    pub ip_echo_url: &'a str,
    pub baseline: Option<&'a str>,
    pub now: u64,
}

pub(crate) const fn path_tier_rank(origin: PathOrigin) -> u8 {
    match origin {
        PathOrigin::ManualPrimary => 0,
        PathOrigin::ManualBackup => 1,
        PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct => 2,
    }
}

pub(crate) fn diversify_candidates(
    candidates: Vec<(usize, CompiledPath)>,
    failed_entry_domain: &str,
) -> Vec<(usize, CompiledPath)> {
    let mut tiers: [Vec<(usize, CompiledPath)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for item in candidates {
        let tier = usize::from(path_tier_rank(item.1.origin)).min(2);
        tiers[tier].push(item);
    }
    let mut out = Vec::new();
    for tier_items in tiers {
        out.extend(diversify_tier(tier_items, failed_entry_domain));
    }
    out
}

fn diversify_tier(items: Vec<(usize, CompiledPath)>, failed_entry_domain: &str) -> Vec<(usize, CompiledPath)> {
    let mut primary_buckets: Vec<VecDeque<(usize, CompiledPath)>> = Vec::new();
    let mut domain_pos: HashMap<String, usize> = HashMap::new();
    let mut deprioritized = Vec::new();

    for (idx, path) in items {
        if !failed_entry_domain.is_empty() && path.entry_domain == failed_entry_domain {
            deprioritized.push((idx, path));
            continue;
        }
        if let Some(&pos) = domain_pos.get(&path.entry_domain) {
            primary_buckets[pos].push_back((idx, path));
        } else {
            let pos = primary_buckets.len();
            domain_pos.insert(path.entry_domain.clone(), pos);
            primary_buckets.push(VecDeque::from([(idx, path)]));
        }
    }

    let mut out = Vec::new();
    loop {
        let mut progressed = false;
        for q in &mut primary_buckets {
            if let Some(item) = q.pop_front() {
                out.push(item);
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    out.extend(deprioritized);
    out
}

pub(crate) async fn probe_failover_wave<G: MihomoGateway>(
    gateway: &G,
    batch: Vec<(usize, CompiledPath)>,
    url: &str,
    timeout_ms: u32,
    concurrency: usize,
) -> (Vec<(usize, CompiledPath, u32)>, Vec<CompiledPath>) {
    let results: Vec<(usize, CompiledPath, Option<u32>)> = stream::iter(batch)
        .map(|(idx, path)| async move {
            let rtt = gateway.delay_proxy(&path.obj_name, url, timeout_ms).await.ok();
            (idx, path, rtt)
        })
        .buffer_unordered(concurrency.max(1))
        .collect()
        .await;

    let mut alive = Vec::new();
    let mut failed = Vec::new();
    for (idx, path, maybe_rtt) in results {
        match maybe_rtt {
            Some(rtt) => alive.push((idx, path, rtt)),
            None => failed.push(path),
        }
    }
    alive.sort_by_key(|(idx, path, rtt)| (path_tier_rank(path.origin), *rtt, *idx));
    (alive, failed)
}

pub(crate) fn take_unpruned_batch(
    queue: &mut VecDeque<(usize, CompiledPath)>,
    cluster_fails: &HashMap<PathClusterKey, u8>,
    limit: usize,
) -> Vec<(usize, CompiledPath)> {
    let mut batch = Vec::with_capacity(limit);
    while batch.len() < limit {
        let Some((idx, path)) = queue.pop_front() else {
            break;
        };
        let is_auto = matches!(path.origin, PathOrigin::Auto1Hop | PathOrigin::Auto2Hop);
        if is_auto {
            let key = path_cluster_key(&path);
            if cluster_fails.get(&key).copied().unwrap_or(0) >= FAILOVER_CLUSTER_FAIL_LIMIT {
                continue;
            }
        }
        batch.push((idx, path));
    }
    batch
}

pub(crate) fn take_rescue_batch(
    tripped: Vec<(usize, CompiledPath)>,
    cluster_fails: &HashMap<PathClusterKey, u8>,
    limit: usize,
) -> Vec<(usize, CompiledPath)> {
    let mut batch = Vec::with_capacity(limit);
    let mut seen_entries = HashSet::new();
    let mut deferred = Vec::new();
    for item in tripped {
        if batch.len() >= limit {
            break;
        }
        let is_auto = matches!(item.1.origin, PathOrigin::Auto1Hop | PathOrigin::Auto2Hop);
        let cluster_failed_now = is_auto && cluster_fails.get(&path_cluster_key(&item.1)).copied().unwrap_or(0) > 0;
        if !cluster_failed_now && seen_entries.insert(item.1.entry_domain.clone()) {
            batch.push(item);
        } else {
            deferred.push(item);
        }
    }
    for item in deferred {
        if batch.len() >= limit {
            break;
        }
        batch.push(item);
    }
    batch
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub(crate) async fn probe_and_apply_wave(
        &self,
        ctx: &WaveProbeContext<'_>,
        batch: Vec<(usize, CompiledPath)>,
        timeout_ms: u32,
        cluster_fails: &mut HashMap<PathClusterKey, u8>,
        failed_to_trip: &mut Vec<CompiledPath>,
    ) -> Result<bool, ChainError> {
        let (alive, failed) = probe_failover_wave(
            self.gateway.as_ref(),
            batch,
            ctx.probe_url,
            timeout_ms,
            FAILOVER_CONCURRENCY,
        )
        .await;
        for dead in failed {
            let count = cluster_fails.entry(path_cluster_key(&dead)).or_insert(0);
            *count = count.saturating_add(1);
            failed_to_trip.push(dead);
        }
        for (idx, candidate, rtt) in alive {
            match self
                .verify_failover_candidate_ip(
                    ctx.exit_id,
                    ctx.lock,
                    &candidate.obj_name,
                    ctx.baseline,
                    ctx.ip_echo_url,
                )
                .await
            {
                None => return Ok(true),
                Some(false) => continue,
                Some(true) => {}
            }
            self.apply_failover_winner(ctx, idx, candidate, rtt, failed_to_trip)
                .await?;
            return Ok(true);
        }
        Ok(false)
    }

    async fn apply_failover_winner(
        &self,
        ctx: &WaveProbeContext<'_>,
        idx: usize,
        candidate: CompiledPath,
        rtt: u32,
        failed_to_trip: &[CompiledPath],
    ) -> Result<(), ChainError> {
        self.gateway
            .select_group_proxy(ctx.selector_group, &candidate.obj_name)
            .await?;
        let mut state = ctx.lock.lock().await;
        for dead in failed_to_trip {
            if dead.path_id != candidate.path_id {
                trip_breakers(&mut state, dead, ctx.now);
            }
        }
        state.path_breakers.remove(&candidate.path_id);
        state.entry_breakers.remove(&candidate.entry_domain);
        state.active_path_idx = idx;
        state.last_failover_ts = Some(ctx.now);
        state.primary_recovery_streak = 0;
        state.telemetry.consecutive_failures = 0;
        state.telemetry.last_rtt_ms = Some(rtt);
        state.telemetry.broken_paths = state
            .path_breakers
            .iter()
            .filter(|(_, b)| b.until_ts > ctx.now)
            .map(|(id, _)| id.clone())
            .collect();
        let is_degraded = is_manual_degraded(&state.info.paths, &candidate);
        apply_active_path_meta(&mut state.telemetry, &candidate);
        state.telemetry.state = if matches!(candidate.origin, PathOrigin::ManualPrimary | PathOrigin::ManualBackup) {
            ExitRuntimeState::ManualRunning {
                active_path_obj: candidate.obj_name,
                degraded: is_degraded,
            }
        } else {
            ExitRuntimeState::DegradedGuard {
                active_path_obj: candidate.obj_name,
            }
        };
        state.telemetry.message = Some("Switched to surviving backup/fallback path".to_owned());
        drop(state);
        Ok(())
    }

    async fn verify_failover_candidate_ip(
        &self,
        exit_id: &str,
        lock: &Arc<Mutex<ExitGuardState>>,
        obj_name: &str,
        baseline: Option<&str>,
        ip_echo_url: &str,
    ) -> Option<bool> {
        let Some(baseline_ip) = baseline else {
            return Some(true);
        };
        let observed = if let Some(cached) = self.cached_verified_ip(exit_id, obj_name).await {
            cached
        } else {
            let Ok(fetched) = self.gateway.fetch_exit_ip(obj_name, ip_echo_url).await else {
                return Some(false);
            };
            self.cache_verified_ip(exit_id, obj_name, &fetched).await;
            fetched
        };
        if observed != baseline_ip {
            self.invalidate_exit_ip_cache(exit_id).await;
            let mut state = lock.lock().await;
            state.telemetry.observed_exit_ip = Some(observed.clone());
            state.telemetry.state = ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift {
                    baseline_ip: baseline_ip.to_owned(),
                    observed_ip: observed,
                },
            };
            state.telemetry.message = Some("Detected exit IP drift before failover; frozen".to_owned());
            drop(state);
            return None;
        }
        Some(true)
    }
}
