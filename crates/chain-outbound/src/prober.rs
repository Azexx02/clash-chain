use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::model::ProbeSettings;
use crate::scan_types::{ManualScanReport, PathScanEntry};
use crate::supervisor::{apply_active_path_meta, running_state};
use crate::telemetry::{ExitRuntimeState, FreezeReason};
use std::collections::HashMap;
use tokio_util::sync::CancellationToken;

const STAGE1_TIMEOUT_MS: u32 = 5_000;
const MAX_STAGE2_CANDIDATES: usize = 12;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn scan_exit(&self, exit_id: &str, cancel: CancellationToken) -> Result<ManualScanReport, ChainError> {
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
        let baseline = self.baselines.read().await.get(exit_id).cloned();
        let probe = self.probe.read().await.clone();
        run_manual_funnel_scan(&info, &probe, self.gateway.as_ref(), baseline.as_deref(), cancel).await
    }

    pub async fn apply_path_override(&self, exit_id: &str, path_obj: &str) -> Result<(), ChainError> {
        let lock = self
            .exits
            .read()
            .await
            .get(exit_id)
            .cloned()
            .ok_or_else(|| ChainError::ExitNotFound {
                exit_id: exit_id.to_owned(),
            })?;
        let mut state = lock.lock().await;
        let Some((idx, path)) = state
            .info
            .paths
            .iter()
            .enumerate()
            .find(|(_, p)| p.obj_name == path_obj)
            .map(|(i, p)| (i, p.clone()))
        else {
            return Err(ChainError::DagValidation {
                exit_id: exit_id.to_owned(),
                reason: format!("path '{path_obj}' does not belong to exit '{exit_id}'"),
            });
        };

        let probe = self.probe.read().await.clone();
        if let Some(baseline) = state.telemetry.baseline_exit_ip.clone() {
            let observed = self.gateway.fetch_exit_ip(path_obj, &probe.ip_echo_url).await?;
            state.telemetry.observed_exit_ip = Some(observed.clone());
            if observed != baseline {
                state.telemetry.state = ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift {
                        baseline_ip: baseline,
                        observed_ip: observed,
                    },
                };
                state.telemetry.message = Some("Detected exit IP drift before applying path; frozen".to_owned());
                drop(state);
                self.bump_revision();
                return Ok(());
            }
        }

        self.gateway
            .select_group_proxy(&state.info.selector_group, path_obj)
            .await?;
        state.active_path_idx = idx;
        state.telemetry.consecutive_failures = 0;
        apply_active_path_meta(&mut state.telemetry, &path);
        state.telemetry.state = running_state(&path, idx > 0);
        state.telemetry.message = Some("Applied scanned path selection".to_owned());
        drop(state);
        self.bump_revision();
        Ok(())
    }
}

pub async fn run_manual_funnel_scan<G: MihomoGateway>(
    info: &CompiledExitInfo,
    probe: &ProbeSettings,
    gateway: &G,
    baseline_exit_ip: Option<&str>,
    cancel: CancellationToken,
) -> Result<ManualScanReport, ChainError> {
    let target_url = probe
        .targets
        .first()
        .cloned()
        .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());

    let (mut entries, cancelled) = run_stage1_funnel(&info.paths, probe, gateway, &target_url, &cancel).await;
    let mut total_bytes_used = 0u64;

    if !cancelled {
        let stage2_done = run_stage2_throughput(&mut entries, probe, gateway, &mut total_bytes_used, &cancel).await;
        if !stage2_done {
            let recommended = verify_recommended_ip(&mut entries, probe, gateway, baseline_exit_ip).await;
            return Ok(ManualScanReport {
                exit_id: info.exit_id.clone(),
                cancelled: false,
                total_bytes_used,
                recommended_path_id: recommended,
                entries,
            });
        }
    }

    Ok(ManualScanReport {
        exit_id: info.exit_id.clone(),
        cancelled: true,
        total_bytes_used,
        recommended_path_id: None,
        entries,
    })
}

async fn run_stage1_funnel<G: MihomoGateway>(
    paths: &[CompiledPath],
    probe: &ProbeSettings,
    gateway: &G,
    target_url: &str,
    cancel: &CancellationToken,
) -> (Vec<PathScanEntry>, bool) {
    let mut entries = Vec::with_capacity(paths.len());
    let mut one_hop_rtts: HashMap<(String, String), u32> = HashMap::new();

    for path in paths.iter().filter(|p| p.hops.len() <= 1) {
        if cancel.is_cancelled() {
            return (entries, true);
        }
        let rtt = gateway
            .delay_proxy(&path.obj_name, target_url, STAGE1_TIMEOUT_MS)
            .await
            .ok();
        if let (Some(rtt_ms), [hop1]) = (rtt, path.hops.as_slice()) {
            one_hop_rtts.insert((hop1.source_id.clone(), hop1.fingerprint.clone()), rtt_ms);
        }
        let pruned_reason = rtt.is_none().then(|| "Stage 1 HTTP 204 timeout".to_owned());
        entries.push(make_stage1_entry(path, rtt, None, None, pruned_reason, false));
    }

    for path in paths.iter().filter(|p| p.hops.len() >= 2) {
        if cancel.is_cancelled() {
            return (entries, true);
        }
        let single_hop_rtt = path.hops.first().and_then(|h1| {
            one_hop_rtts
                .get(&(h1.source_id.clone(), h1.fingerprint.clone()))
                .copied()
        });
        let rtt = gateway
            .delay_proxy(&path.obj_name, target_url, STAGE1_TIMEOUT_MS)
            .await
            .ok();
        let (detour_ms, pruned_reason, bridge_bypass) = evaluate_2hop_stage1(rtt, single_hop_rtt, probe);
        entries.push(make_stage1_entry(
            path,
            rtt,
            single_hop_rtt,
            detour_ms,
            pruned_reason,
            bridge_bypass,
        ));
    }

    (entries, false)
}

fn evaluate_2hop_stage1(
    rtt_2hop: Option<u32>,
    single_hop_rtt: Option<u32>,
    probe: &ProbeSettings,
) -> (Option<i32>, Option<String>, bool) {
    let Some(rtt) = rtt_2hop else {
        return (None, Some("Stage 1 2-hop HTTP 204 timeout".to_owned()), false);
    };
    if rtt > probe.max_2hop_rtt_ms {
        return (
            None,
            Some(format!(
                "2-hop RTT {rtt}ms exceeds {}ms threshold",
                probe.max_2hop_rtt_ms
            )),
            false,
        );
    }
    if let Some(rtt1) = single_hop_rtt {
        let delta = i32::try_from(rtt).unwrap_or(i32::MAX) - i32::try_from(rtt1).unwrap_or(0);
        if delta > probe.max_detour_ms {
            return (
                Some(delta),
                Some(format!("Detour delta +{delta}ms exceeds +{}ms", probe.max_detour_ms)),
                false,
            );
        }
        return (Some(delta), None, false);
    }
    // Bridge-bypass exception: direct 1-hop timed out, while 2-hop bridge succeeded within RTT budget.
    (None, None, true)
}

async fn run_stage2_throughput<G: MihomoGateway>(
    entries: &mut [PathScanEntry],
    probe: &ProbeSettings,
    gateway: &G,
    total_bytes_used: &mut u64,
    cancel: &CancellationToken,
) -> bool {
    let mut candidate_indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pruned_reason.is_none() && e.rtt_ms.is_some())
        .map(|(idx, _)| idx)
        .collect();
    candidate_indices.sort_by_key(|&idx| entries[idx].rtt_ms.unwrap_or(u32::MAX));
    candidate_indices.truncate(MAX_STAGE2_CANDIDATES);

    let max_bytes = usize::try_from(probe.max_download_kb)
        .unwrap_or(1024)
        .saturating_mul(1024);
    for idx in candidate_indices {
        if cancel.is_cancelled() {
            return true;
        }
        let obj_name = entries[idx].obj_name.clone();
        if let Ok(sample) = gateway
            .measure_throughput(
                &obj_name,
                &probe.throughput_probe_url,
                probe.probe_duration_ms,
                max_bytes,
            )
            .await
        {
            *total_bytes_used = total_bytes_used.saturating_add(sample.bytes_transferred);
            entries[idx].ttfb_ms = Some(sample.ttfb_ms);
            entries[idx].throughput_kbps = Some(sample.throughput_kbps);
            entries[idx].score = sample.throughput_kbps;
        } else if let Some(rtt) = entries[idx].rtt_ms {
            entries[idx].score = 1_000u32.saturating_sub(rtt.min(999));
        }
    }
    false
}

async fn verify_recommended_ip<G: MihomoGateway>(
    entries: &mut [PathScanEntry],
    probe: &ProbeSettings,
    gateway: &G,
    baseline_exit_ip: Option<&str>,
) -> Option<String> {
    let best_idx = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pruned_reason.is_none() && e.rtt_ms.is_some())
        .max_by_key(|(_, e)| (e.throughput_kbps.unwrap_or(0), e.score))
        .map(|(idx, _)| idx)?;

    let obj = entries[best_idx].obj_name.clone();
    if let Ok(ip) = gateway.fetch_exit_ip(&obj, &probe.ip_echo_url).await {
        entries[best_idx].observed_exit_ip = Some(ip.clone());
        if baseline_exit_ip.is_none_or(|b| b == ip) {
            return Some(entries[best_idx].path_id.clone());
        }
        entries[best_idx].pruned_reason = Some(format!("IP drift mismatch ({ip})"));
        return None;
    }
    Some(entries[best_idx].path_id.clone())
}

fn make_stage1_entry(
    path: &CompiledPath,
    rtt_ms: Option<u32>,
    single_hop_rtt_ms: Option<u32>,
    detour_ms: Option<i32>,
    pruned_reason: Option<String>,
    bridge_bypass: bool,
) -> PathScanEntry {
    PathScanEntry {
        path_id: path.path_id.clone(),
        obj_name: path.obj_name.clone(),
        origin: path.origin,
        hops: path.hops.iter().map(|h| h.display_name.clone()).collect(),
        rtt_ms,
        single_hop_rtt_ms,
        detour_ms,
        pruned_reason,
        bridge_bypass,
        ttfb_ms: None,
        throughput_kbps: None,
        observed_exit_ip: None,
        score: 0,
    }
}
