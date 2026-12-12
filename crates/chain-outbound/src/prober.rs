use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::model::ProbeSettings;
use crate::prober_verify::{apply_stage2_result, cancelled_report, verify_top_candidates_ip};
use crate::scan_stage0::{make_progress, run_stage0_precheck};
use crate::scan_stage1::run_stage1_funnel;
use crate::scan_types::{ManualScanReport, PathScanEntry, ScanProgress, ScanStage};
use crate::telemetry::PathOrigin;
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use tokio_util::sync::CancellationToken;

const MAX_STAGE2_CANDIDATES: usize = 8;
const STAGE2_CONCURRENCY: usize = 3;
const STAGE2_SCAN_DURATION_MS: u64 = 1_500;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn scan_exit(&self, exit_id: &str, cancel: CancellationToken) -> Result<ManualScanReport, ChainError> {
        self.scan_exit_with_progress(exit_id, cancel, |_| {}).await
    }

    pub async fn scan_exit_with_progress(
        &self,
        exit_id: &str,
        cancel: CancellationToken,
        on_progress: impl Fn(ScanProgress) + Send + Sync,
    ) -> Result<ManualScanReport, ChainError> {
        let lock = self
            .exits
            .read()
            .await
            .get(exit_id)
            .cloned()
            .ok_or_else(|| ChainError::ExitNotFound {
                exit_id: exit_id.to_owned(),
            })?;
        let info = lock.lock().await.info.clone();
        if info.paused {
            return Err(ChainError::IpProbe {
                detail: format!("固定出口 '{}' 已暂停，请先取消暂停后再执行链路扫描", info.display_name),
            });
        }
        let baseline = self.baselines.read().await.get(exit_id).cloned();
        let probe = self.probe.read().await.clone();
        let report = run_manual_funnel_scan_with_progress(
            &info,
            &probe,
            self.gateway.as_ref(),
            baseline.as_deref(),
            cancel,
            on_progress,
        )
        .await?;

        if !report.cancelled {
            for entry in &report.entries {
                if let Some(rtt) = entry.rtt_ms {
                    self.cache_recent_rtt(exit_id, &entry.obj_name, rtt).await;
                }
                if let Some(ip) = &entry.observed_exit_ip {
                    self.cache_verified_ip(exit_id, &entry.obj_name, ip).await;
                }
            }
        }
        Ok(report)
    }
}

pub async fn run_manual_funnel_scan<G: MihomoGateway>(
    info: &CompiledExitInfo,
    probe: &ProbeSettings,
    gateway: &G,
    baseline_exit_ip: Option<&str>,
    cancel: CancellationToken,
) -> Result<ManualScanReport, ChainError> {
    run_manual_funnel_scan_with_progress(info, probe, gateway, baseline_exit_ip, cancel, |_| {}).await
}

pub async fn run_manual_funnel_scan_with_progress<G: MihomoGateway>(
    info: &CompiledExitInfo,
    probe: &ProbeSettings,
    gateway: &G,
    baseline_exit_ip: Option<&str>,
    cancel: CancellationToken,
    on_progress: impl Fn(ScanProgress) + Send + Sync,
) -> Result<ManualScanReport, ChainError> {
    let target_url = probe
        .targets
        .first()
        .cloned()
        .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());

    let (unreachable_first_hops, precheck_cancelled) =
        run_stage0_precheck(info, gateway, &target_url, &cancel, &on_progress).await;
    let skipped = unreachable_first_hops.len();
    if precheck_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped,
        ));
        return Ok(cancelled_report(&info.exit_id, 0, Vec::new()));
    }

    let (mut entries, s1_cancelled) = run_stage1_funnel(
        &info.exit_id,
        &info.paths,
        &unreachable_first_hops,
        probe,
        gateway,
        &target_url,
        &cancel,
        &on_progress,
    )
    .await;
    let mut total_bytes_used = 0u64;
    if s1_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped,
        ));
        return Ok(cancelled_report(&info.exit_id, total_bytes_used, entries));
    }

    if run_stage2_throughput(
        &info.exit_id,
        &info.paths,
        &mut entries,
        probe,
        gateway,
        &mut total_bytes_used,
        skipped,
        &cancel,
        &on_progress,
    )
    .await
    {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped,
        ));
        return Ok(cancelled_report(&info.exit_id, total_bytes_used, entries));
    }

    let (recommended, v_cancelled) = verify_top_candidates_ip(
        &info.exit_id,
        &mut entries,
        probe,
        gateway,
        baseline_exit_ip,
        skipped,
        &cancel,
        &on_progress,
    )
    .await;
    if v_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped,
        ));
        return Ok(cancelled_report(&info.exit_id, total_bytes_used, entries));
    }

    let total_paths = u32::try_from(entries.len()).unwrap_or(u32::MAX);
    on_progress(make_progress(
        &info.exit_id,
        ScanStage::Done,
        total_paths,
        total_paths,
        "扫描完成",
        skipped,
    ));
    Ok(ManualScanReport {
        exit_id: info.exit_id.clone(),
        cancelled: false,
        total_bytes_used,
        recommended_path_id: recommended,
        entries,
    })
}

fn select_diversified_stage2_indices(paths: &[CompiledPath], entries: &[PathScanEntry]) -> Vec<usize> {
    let entry_map: HashMap<&str, &str> = paths
        .iter()
        .map(|p| (p.path_id.as_str(), p.entry_domain.as_str()))
        .collect();
    let mut alive: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pruned_reason.is_none() && e.rtt_ms.is_some())
        .map(|(idx, _)| idx)
        .collect();
    alive.sort_by_key(|&idx| {
        let is_manual = matches!(
            entries[idx].origin,
            PathOrigin::ManualPrimary | PathOrigin::ManualBackup
        );
        (!is_manual, entries[idx].rtt_ms.unwrap_or(u32::MAX))
    });

    let mut picked = Vec::with_capacity(MAX_STAGE2_CANDIDATES);
    let mut used = HashSet::new();
    let mut domain_counts: HashMap<&str, usize> = HashMap::new();
    for &idx in &alive {
        if picked.len() >= MAX_STAGE2_CANDIDATES {
            break;
        }
        let domain = entry_map.get(entries[idx].path_id.as_str()).copied().unwrap_or("");
        let cnt = domain_counts.entry(domain).or_insert(0);
        if domain.is_empty() || *cnt < 2 {
            *cnt += 1;
            used.insert(idx);
            picked.push(idx);
        }
    }
    for idx in alive {
        if picked.len() >= MAX_STAGE2_CANDIDATES {
            break;
        }
        if used.insert(idx) {
            picked.push(idx);
        }
    }
    picked
}

#[allow(clippy::too_many_arguments)]
async fn run_stage2_throughput<G: MihomoGateway>(
    exit_id: &str,
    paths: &[CompiledPath],
    entries: &mut [PathScanEntry],
    probe: &ProbeSettings,
    gateway: &G,
    total_bytes_used: &mut u64,
    skipped_relays: usize,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> bool {
    let candidate_indices = select_diversified_stage2_indices(paths, entries);
    if candidate_indices.is_empty() {
        return false;
    }

    let total = u32::try_from(candidate_indices.len()).unwrap_or(u32::MAX);
    let max_bytes = usize::try_from(probe.max_download_kb)
        .unwrap_or(1024)
        .saturating_mul(1024);
    let duration_ms = probe.probe_duration_ms.clamp(400, STAGE2_SCAN_DURATION_MS);
    let leader_kbps = Arc::new(AtomicU32::new(0));
    let completed = AtomicU32::new(0);
    let bytes_acc = AtomicU64::new(0);
    on_progress(make_progress(
        exit_id,
        ScanStage::Stage2,
        0,
        total,
        "并发吞吐锦标赛测速",
        skipped_relays,
    ));

    let tasks: Vec<(usize, String, String)> = candidate_indices
        .into_iter()
        .map(|idx| {
            let label = if entries[idx].hops.is_empty() {
                "本机直连".to_owned()
            } else {
                entries[idx].hops.join(" → ")
            };
            (idx, entries[idx].obj_name.clone(), label)
        })
        .collect();

    let mut s = stream::iter(tasks)
        .map(|(idx, obj_name, label)| {
            let leader = Arc::clone(&leader_kbps);
            async move {
                let res = gateway
                    .measure_throughput_guided(&obj_name, &probe.throughput_probe_url, duration_ms, max_bytes, leader)
                    .await;
                (idx, label, res)
            }
        })
        .buffer_unordered(STAGE2_CONCURRENCY);

    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                *total_bytes_used = total_bytes_used.saturating_add(bytes_acc.load(Ordering::Relaxed));
                return true;
            }
            item = s.next() => item,
        };
        let Some((idx, label, res)) = next else { break };
        apply_stage2_result(&mut entries[idx], res, &bytes_acc);
        let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
        on_progress(make_progress(
            exit_id,
            ScanStage::Stage2,
            done.min(total),
            total,
            &label,
            skipped_relays,
        ));
    }

    *total_bytes_used = total_bytes_used.saturating_add(bytes_acc.load(Ordering::Relaxed));
    false
}
