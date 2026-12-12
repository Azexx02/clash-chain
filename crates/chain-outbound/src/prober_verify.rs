use crate::error::ChainError;
use crate::gateway::MihomoGateway;
use crate::model::ProbeSettings;
use crate::scan_stage0::make_progress;
use crate::scan_types::{ManualScanReport, PathScanEntry, ScanProgress, ScanStage, ThroughputSample};
use crate::scoring::compute_route_score_u32;
use futures::stream::{self, StreamExt as _};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio_util::sync::CancellationToken;

const VERIFY_TOP_N: usize = 3;

pub(crate) fn apply_stage2_result(
    entry: &mut PathScanEntry,
    res: Result<ThroughputSample, ChainError>,
    bytes_acc: &AtomicU64,
) {
    match res {
        Ok(sample) => {
            bytes_acc.fetch_add(sample.bytes_transferred, Ordering::Relaxed);
            entry.ttfb_ms = Some(sample.ttfb_ms);
            entry.throughput_kbps = Some(sample.throughput_kbps);
            entry.score = compute_route_score_u32(sample.throughput_kbps, sample.ttfb_ms, 1.0, entry.hops.len());
        }
        Err(err) => {
            entry.throughput_error = Some(err.to_string());
            if let Some(rtt) = entry.rtt_ms {
                entry.score = 1_000u32.saturating_sub(rtt.min(999));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn verify_top_candidates_ip<G: MihomoGateway>(
    exit_id: &str,
    entries: &mut [PathScanEntry],
    probe: &ProbeSettings,
    gateway: &G,
    baseline_exit_ip: Option<&str>,
    skipped_relays: usize,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> (Option<String>, bool) {
    let mut ranked: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pruned_reason.is_none() && e.rtt_ms.is_some())
        .map(|(idx, _)| idx)
        .collect();
    ranked.sort_by(|&a, &b| {
        (entries[b].score, entries[b].throughput_kbps.unwrap_or(0))
            .cmp(&(entries[a].score, entries[a].throughput_kbps.unwrap_or(0)))
    });
    ranked.truncate(VERIFY_TOP_N);
    if ranked.is_empty() {
        return (None, false);
    }

    on_progress(make_progress(
        exit_id,
        ScanStage::VerifyIp,
        0,
        u32::try_from(ranked.len()).unwrap_or(1),
        "并行核验前排候选出口 IP",
        skipped_relays,
    ));

    let checks: Vec<(usize, Result<String, ChainError>)> = tokio::select! {
        biased;
        () = cancel.cancelled() => return (None, true),
        res = stream::iter(ranked.iter().copied())
            .map(|idx| {
                let obj = entries[idx].obj_name.clone();
                async move { (idx, gateway.fetch_exit_ip(&obj, &probe.ip_echo_url).await) }
            })
            .buffer_unordered(VERIFY_TOP_N)
            .collect::<Vec<_>>() => res,
    };

    let mut check_map: HashMap<usize, Result<String, ChainError>> = checks.into_iter().collect();
    for idx in ranked {
        if let Some(Ok(ip)) = check_map.remove(&idx) {
            entries[idx].observed_exit_ip = Some(ip.clone());
            if baseline_exit_ip.is_none_or(|b| b == ip) {
                return (Some(entries[idx].path_id.clone()), false);
            }
            entries[idx].pruned_reason = Some(format!("IP drift mismatch ({ip})"));
        } else {
            return (Some(entries[idx].path_id.clone()), false);
        }
    }
    (None, false)
}

pub(crate) fn cancelled_report(exit_id: &str, total_bytes_used: u64, entries: Vec<PathScanEntry>) -> ManualScanReport {
    ManualScanReport {
        exit_id: exit_id.to_owned(),
        cancelled: true,
        total_bytes_used,
        recommended_path_id: None,
        entries,
    }
}
