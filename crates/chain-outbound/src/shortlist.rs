use crate::budget::format_path_label;
use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::history_filter::{
    MeasuredOutcome, detect_bulk_timeout_sources, pick_distinct_and_pinned, should_discard_round_offline,
};
use crate::model::ProbeSettings;
use crate::pool_slots::is_loopback_path;
use crate::supervisor::is_path_broken;
use crate::telemetry::PathOrigin;
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use tokio::sync::Mutex;

const STAGE1_FILTER_TIMEOUT_MS: u32 = 1_800;
const SHORTLIST_TARGET: usize = 5;
const SHORTLIST_TP_CONCURRENCY: usize = 3;
const KEEPWARM_CONCURRENCY: usize = 4;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub(crate) async fn select_shortlist_unlocked(
        &self,
        lock: &Arc<Mutex<crate::supervisor::ExitGuardState>>,
        probe: &ProbeSettings,
        active: &CompiledPath,
        now: u64,
    ) -> Vec<CompiledPath> {
        let (exit_fp, pinned, mut prior_pool, remaining_pool, offset) = {
            let mut state = lock.lock().await;
            let backups: Vec<CompiledPath> = state
                .info
                .paths
                .iter()
                .filter(|p| p.origin == PathOrigin::ManualBackup && !is_path_broken(&state, p, now))
                .cloned()
                .collect();
            let has_backups = !backups.is_empty();
            let has_real_path = state
                .info
                .paths
                .iter()
                .any(|p| !is_path_broken(&state, p, now) && !is_loopback_path(p));
            let prior_pool = if has_backups {
                backups
            } else {
                state
                    .info
                    .paths
                    .iter()
                    .filter(|p| {
                        p.origin == PathOrigin::Auto1Hop
                            && !is_path_broken(&state, p, now)
                            && (!has_real_path || !is_loopback_path(p))
                    })
                    .cloned()
                    .collect()
            };
            let remaining_pool: Vec<CompiledPath> = if has_backups {
                prior_pool
                    .iter()
                    .filter(|p| p.path_id != active.path_id)
                    .cloned()
                    .collect()
            } else {
                state
                    .info
                    .paths
                    .iter()
                    .filter(|p| {
                        p.path_id != active.path_id
                            && !is_path_broken(&state, p, now)
                            && (!has_real_path || !is_loopback_path(p))
                    })
                    .cloned()
                    .collect()
            };
            let offset = state.ranker.exploration_cursor;
            state.ranker.exploration_cursor = state.ranker.exploration_cursor.wrapping_add(1);
            (
                state.info.exit_fingerprint.clone(),
                state.ranker.pinned_challenger.clone(),
                prior_pool,
                remaining_pool,
                offset,
            )
        };

        self.sort_paths_by_prior(&mut prior_pool, &exit_fp, now).await;

        let mut picked = vec![active.clone()];
        let mut used_ids: HashSet<String> = HashSet::from([active.path_id.clone()]);
        let mut used_entries: HashSet<String> = HashSet::from([active.entry_domain.clone()]);
        pick_distinct_and_pinned(
            &prior_pool,
            &remaining_pool,
            pinned.as_deref(),
            &mut used_ids,
            &mut used_entries,
            &mut picked,
        );

        let remaining: Vec<CompiledPath> = remaining_pool
            .into_iter()
            .filter(|p| !used_ids.contains(&p.path_id))
            .collect();
        if !remaining.is_empty() && picked.len() < SHORTLIST_TARGET {
            let start = offset % remaining.len();
            let rotated: Vec<CompiledPath> = remaining
                .iter()
                .cycle()
                .skip(start)
                .take(remaining.len())
                .cloned()
                .collect();
            let all_paths_snapshot = lock.lock().await.info.paths.clone();
            let two_hop_ok = self
                .filter_2hop_candidates_concurrent(&all_paths_snapshot, &rotated, probe)
                .await;
            for cand in rotated {
                if picked.len() >= SHORTLIST_TARGET {
                    break;
                }
                if cand.origin != PathOrigin::Auto2Hop || two_hop_ok.contains(&cand.path_id) {
                    used_ids.insert(cand.path_id.clone());
                    picked.push(cand);
                }
            }
        }

        let labels: Vec<String> = picked.iter().map(format_path_label).collect();
        lock.lock().await.telemetry.shortlist = labels;
        picked
    }

    async fn filter_2hop_candidates_concurrent(
        &self,
        all_paths: &[CompiledPath],
        rotated: &[CompiledPath],
        probe: &ProbeSettings,
    ) -> HashSet<String> {
        let jobs: Vec<(String, String, Option<String>)> = rotated
            .iter()
            .filter(|p| p.origin == PathOrigin::Auto2Hop)
            .take(SHORTLIST_TARGET * 2)
            .map(|p| {
                let one_hop_obj = p
                    .hops
                    .first()
                    .and_then(|h1| {
                        all_paths
                            .iter()
                            .find(|ap| ap.hops.as_slice() == std::slice::from_ref(h1))
                    })
                    .map(|ap| ap.obj_name.clone());
                (p.path_id.clone(), p.obj_name.clone(), one_hop_obj)
            })
            .collect();
        if jobs.is_empty() {
            return HashSet::new();
        }
        let target_url = probe
            .targets
            .first()
            .cloned()
            .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());
        let max_2hop = probe.max_2hop_rtt_ms;
        let max_detour = probe.max_detour_ms;
        stream::iter(jobs)
            .map(|(path_id, obj_name, one_hop_obj)| {
                let url = target_url.clone();
                async move {
                    let rtt_2hop = self
                        .gateway
                        .delay_proxy(&obj_name, &url, STAGE1_FILTER_TIMEOUT_MS)
                        .await
                        .ok()?;
                    if rtt_2hop > max_2hop {
                        return None;
                    }
                    if let Some(one_obj) = one_hop_obj
                        && let Ok(rtt_1hop) = self.gateway.delay_proxy(&one_obj, &url, STAGE1_FILTER_TIMEOUT_MS).await
                    {
                        let delta = i32::try_from(rtt_2hop).unwrap_or(i32::MAX) - i32::try_from(rtt_1hop).unwrap_or(0);
                        return (delta <= max_detour).then_some(path_id);
                    }
                    Some(path_id)
                }
            })
            .buffer_unordered(6)
            .filter_map(std::future::ready)
            .collect()
            .await
    }

    pub(crate) async fn run_keepwarm_probes_unlocked(&self, paths: &[CompiledPath], probe: &ProbeSettings) {
        let target_url = probe
            .targets
            .first()
            .map_or("https://cp.cloudflare.com/generate_204", String::as_str);
        let objs: Vec<String> = paths
            .iter()
            .filter(|p| matches!(p.origin, PathOrigin::ManualBackup | PathOrigin::Auto2Hop))
            .take(4)
            .map(|p| p.obj_name.clone())
            .collect();
        stream::iter(objs)
            .map(|obj| async move {
                let _ = self.gateway.delay_proxy(&obj, target_url, 2_000).await;
            })
            .buffer_unordered(KEEPWARM_CONCURRENCY)
            .collect::<Vec<()>>()
            .await;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn measure_shortlist_concurrent(
        &self,
        exit_id: &str,
        exit_fp: &str,
        subscription_proxy_map: &HashMap<String, Vec<(String, String)>>,
        relay_proxy_map: &HashMap<(String, String), String>,
        observed_ip: Option<&str>,
        probe: &ProbeSettings,
        shortlist: &[CompiledPath],
        now: u64,
    ) -> Option<(Vec<MeasuredOutcome>, HashSet<String>)> {
        let max_bytes = usize::try_from(probe.max_download_kb)
            .unwrap_or(1024)
            .saturating_mul(1024);
        let leader_kbps = Arc::new(AtomicU32::new(0));
        let outcomes: Vec<MeasuredOutcome> = stream::iter(shortlist.iter().cloned())
            .map(|path| {
                let leader = Arc::clone(&leader_kbps);
                async move {
                    let can_spend = self.budget.lock().await.can_spend(
                        exit_id,
                        now,
                        probe.per_exit_daily_budget_mb,
                        probe.global_daily_budget_mb,
                    );
                    if !can_spend {
                        return None;
                    }
                    match self
                        .gateway
                        .measure_throughput_guided(
                            &path.obj_name,
                            &probe.throughput_probe_url,
                            probe.probe_duration_ms,
                            max_bytes,
                            leader,
                        )
                        .await
                    {
                        Ok(sample) => {
                            self.budget
                                .lock()
                                .await
                                .record_spend(exit_id, now, sample.bytes_transferred);
                            Some(MeasuredOutcome {
                                path,
                                ok: true,
                                throughput_kbps: sample.throughput_kbps,
                                ttfb_ms: sample.ttfb_ms,
                                observed_ip: observed_ip.map(str::to_owned),
                            })
                        }
                        Err(_) => Some(MeasuredOutcome {
                            path,
                            ok: false,
                            throughput_kbps: 0,
                            ttfb_ms: 0,
                            observed_ip: None,
                        }),
                    }
                }
            })
            .buffer_unordered(SHORTLIST_TP_CONCURRENCY)
            .filter_map(std::future::ready)
            .collect()
            .await;

        if outcomes.is_empty() {
            return None;
        }
        if should_discard_round_offline(self.gateway.as_ref(), &outcomes, probe).await {
            return Some((Vec::new(), HashSet::new()));
        }

        let bulk_failed = detect_bulk_timeout_sources(
            Arc::clone(&self.gateway),
            subscription_proxy_map,
            relay_proxy_map,
            &outcomes,
            probe,
        )
        .await;
        for outcome in &outcomes {
            let masked_by_bulk =
                !outcome.ok && outcome.path.hops.iter().any(|hop| bulk_failed.contains(&hop.source_id));
            if masked_by_bulk {
                continue;
            }
            self.record_l3_sample(
                exit_fp,
                &outcome.path.path_id,
                outcome.ok,
                outcome.throughput_kbps,
                outcome.ttfb_ms,
                outcome.observed_ip.as_deref(),
                now,
            )
            .await;
        }
        Some((outcomes, bulk_failed))
    }
}
