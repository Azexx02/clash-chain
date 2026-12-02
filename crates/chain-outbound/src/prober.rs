use crate::compiler::CompiledExitInfo;
use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::model::ProbeSettings;
use crate::scan_stage1::{make_progress, run_stage0_precheck, run_stage1_funnel};
use crate::scan_types::{ManualScanReport, PathScanEntry, ScanProgress, ScanStage};
use tokio_util::sync::CancellationToken;

const MAX_STAGE2_CANDIDATES: usize = 12;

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
    if precheck_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            unreachable_first_hops.len(),
        ));
        return Ok(cancelled_report(&info.exit_id, 0, Vec::new()));
    }

    let skipped_relays = unreachable_first_hops.len();
    let (mut entries, stage1_cancelled) = run_stage1_funnel(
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

    if stage1_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped_relays,
        ));
        return Ok(cancelled_report(&info.exit_id, total_bytes_used, entries));
    }

    let stage2_cancelled = run_stage2_throughput(
        &info.exit_id,
        &mut entries,
        probe,
        gateway,
        &mut total_bytes_used,
        skipped_relays,
        &cancel,
        &on_progress,
    )
    .await;
    if stage2_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped_relays,
        ));
        return Ok(cancelled_report(&info.exit_id, total_bytes_used, entries));
    }

    let (recommended, verify_cancelled) = verify_recommended_ip(
        &info.exit_id,
        &mut entries,
        probe,
        gateway,
        baseline_exit_ip,
        skipped_relays,
        &cancel,
        &on_progress,
    )
    .await;
    if verify_cancelled {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Cancelled,
            0,
            0,
            "扫描已取消",
            skipped_relays,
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
        skipped_relays,
    ));
    Ok(ManualScanReport {
        exit_id: info.exit_id.clone(),
        cancelled: false,
        total_bytes_used,
        recommended_path_id: recommended,
        entries,
    })
}

#[allow(clippy::too_many_arguments)]
async fn run_stage2_throughput<G: MihomoGateway>(
    exit_id: &str,
    entries: &mut [PathScanEntry],
    probe: &ProbeSettings,
    gateway: &G,
    total_bytes_used: &mut u64,
    skipped_relays: usize,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> bool {
    let mut candidate_indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pruned_reason.is_none() && e.rtt_ms.is_some())
        .map(|(idx, _)| idx)
        .collect();
    candidate_indices.sort_by_key(|&idx| entries[idx].rtt_ms.unwrap_or(u32::MAX));
    candidate_indices.truncate(MAX_STAGE2_CANDIDATES);

    let total = u32::try_from(candidate_indices.len()).unwrap_or(u32::MAX);
    let max_bytes = usize::try_from(probe.max_download_kb)
        .unwrap_or(1024)
        .saturating_mul(1024);
    for (step, idx) in candidate_indices.into_iter().enumerate() {
        let label = if entries[idx].hops.is_empty() {
            "本机直连".to_owned()
        } else {
            entries[idx].hops.join(" → ")
        };
        on_progress(make_progress(
            exit_id,
            ScanStage::Stage2,
            u32::try_from(step).unwrap_or(u32::MAX),
            total,
            &label,
            skipped_relays,
        ));
        let obj_name = entries[idx].obj_name.clone();
        let res = tokio::select! {
            biased;
            () = cancel.cancelled() => return true,
            sample = gateway.measure_throughput(&obj_name, &probe.throughput_probe_url, probe.probe_duration_ms, max_bytes) => sample,
        };
        match res {
            Ok(sample) => {
                *total_bytes_used = total_bytes_used.saturating_add(sample.bytes_transferred);
                entries[idx].ttfb_ms = Some(sample.ttfb_ms);
                entries[idx].throughput_kbps = Some(sample.throughput_kbps);
                entries[idx].score = sample.throughput_kbps;
            }
            Err(err) => {
                entries[idx].throughput_error = Some(err.to_string());
                if let Some(rtt) = entries[idx].rtt_ms {
                    entries[idx].score = 1_000u32.saturating_sub(rtt.min(999));
                }
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
async fn verify_recommended_ip<G: MihomoGateway>(
    exit_id: &str,
    entries: &mut [PathScanEntry],
    probe: &ProbeSettings,
    gateway: &G,
    baseline_exit_ip: Option<&str>,
    skipped_relays: usize,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> (Option<String>, bool) {
    let Some(best_idx) = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pruned_reason.is_none() && e.rtt_ms.is_some())
        .max_by_key(|(_, e)| (e.throughput_kbps.unwrap_or(0), e.score))
        .map(|(idx, _)| idx)
    else {
        return (None, false);
    };
    on_progress(make_progress(
        exit_id,
        ScanStage::VerifyIp,
        0,
        1,
        "校验推荐路径出口 IP",
        skipped_relays,
    ));
    let obj = entries[best_idx].obj_name.clone();
    let res = tokio::select! {
        biased;
        () = cancel.cancelled() => return (None, true),
        ip_res = gateway.fetch_exit_ip(&obj, &probe.ip_echo_url) => ip_res,
    };
    if let Ok(ip) = res {
        entries[best_idx].observed_exit_ip = Some(ip.clone());
        if baseline_exit_ip.is_none_or(|b| b == ip) {
            return (Some(entries[best_idx].path_id.clone()), false);
        }
        entries[best_idx].pruned_reason = Some(format!("IP drift mismatch ({ip})"));
        return (None, false);
    }
    (Some(entries[best_idx].path_id.clone()), false)
}

fn cancelled_report(exit_id: &str, total_bytes_used: u64, entries: Vec<PathScanEntry>) -> ManualScanReport {
    ManualScanReport {
        exit_id: exit_id.to_owned(),
        cancelled: true,
        total_bytes_used,
        recommended_path_id: None,
        entries,
    }
}
