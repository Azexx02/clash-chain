use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::gateway::MihomoGateway;
use crate::model::ProbeSettings;
use crate::scan_types::{PathScanEntry, ScanProgress, ScanStage};
use std::collections::{HashMap, HashSet};
use tokio_util::sync::CancellationToken;

pub(crate) const STAGE1_TIMEOUT_MS: u32 = 5_000;

pub(crate) async fn run_stage0_precheck<G: MihomoGateway>(
    info: &CompiledExitInfo,
    gateway: &G,
    target_url: &str,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> (HashSet<(String, String)>, bool) {
    let mut counts: HashMap<(String, String), usize> = HashMap::new();
    for path in &info.paths {
        if let Some(first) = path.hops.first() {
            let key = (first.source_id.clone(), first.fingerprint.clone());
            *counts.entry(key).or_insert(0) += 1;
        }
    }

    let mut seen = HashSet::new();
    let mut relays: Vec<((String, String), String, String)> = Vec::new();
    for path in &info.paths {
        if let Some(first) = path.hops.first() {
            let key = (first.source_id.clone(), first.fingerprint.clone());
            if counts.get(&key).copied().unwrap_or(0) >= 2
                && let Some(proxy_name) = info.relay_proxy_map.get(&key)
                && seen.insert(key.clone())
            {
                relays.push((key, proxy_name.clone(), first.display_name.clone()));
            }
        }
    }
    if relays.is_empty() {
        return (HashSet::new(), false);
    }

    let total = u32::try_from(relays.len()).unwrap_or(u32::MAX);
    let mut unreachable = HashSet::new();
    for (idx, (key, proxy_name, label)) in relays.into_iter().enumerate() {
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Precheck,
            u32::try_from(idx).unwrap_or(u32::MAX),
            total,
            &label,
            unreachable.len(),
        ));
        let ok = tokio::select! {
            biased;
            () = cancel.cancelled() => return (unreachable, true),
            res = gateway.delay_proxy(&proxy_name, target_url, STAGE1_TIMEOUT_MS) => res.is_ok(),
        };
        if !ok {
            unreachable.insert(key);
        }
    }
    (unreachable, false)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_stage1_funnel<G: MihomoGateway>(
    exit_id: &str,
    paths: &[CompiledPath],
    unreachable_first_hops: &HashSet<(String, String)>,
    probe: &ProbeSettings,
    gateway: &G,
    target_url: &str,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> (Vec<PathScanEntry>, bool) {
    let mut entries = Vec::with_capacity(paths.len());
    let mut one_hop_rtts: HashMap<(String, String), u32> = HashMap::new();
    let ordered: Vec<&CompiledPath> = paths
        .iter()
        .filter(|p| p.hops.len() <= 1)
        .chain(paths.iter().filter(|p| p.hops.len() >= 2))
        .collect();
    let total = u32::try_from(ordered.len()).unwrap_or(u32::MAX);
    let skipped = unreachable_first_hops.len();

    for (idx, path) in ordered.into_iter().enumerate() {
        let label = format_path_hops(path);
        on_progress(make_progress(
            exit_id,
            ScanStage::Stage1,
            u32::try_from(idx).unwrap_or(u32::MAX),
            total,
            &label,
            skipped,
        ));
        if let Some(first) = path.hops.first()
            && unreachable_first_hops.contains(&(first.source_id.clone(), first.fingerprint.clone()))
        {
            entries.push(make_stage1_entry(
                path,
                None,
                None,
                None,
                Some("首跳中继本机不可达，已跳过".to_owned()),
                false,
            ));
            continue;
        }
        let rtt = tokio::select! {
            biased;
            () = cancel.cancelled() => return (entries, true),
            res = gateway.delay_proxy(&path.obj_name, target_url, STAGE1_TIMEOUT_MS) => res.ok(),
        };
        if path.hops.len() <= 1 {
            if let (Some(rtt_ms), [hop1]) = (rtt, path.hops.as_slice()) {
                one_hop_rtts.insert((hop1.source_id.clone(), hop1.fingerprint.clone()), rtt_ms);
            }
            let pruned_reason = rtt.is_none().then(|| "Stage 1 HTTP 204 timeout".to_owned());
            entries.push(make_stage1_entry(path, rtt, None, None, pruned_reason, false));
        } else {
            let single_hop_rtt = path.hops.first().and_then(|h1| {
                one_hop_rtts
                    .get(&(h1.source_id.clone(), h1.fingerprint.clone()))
                    .copied()
            });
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
    // Bridge-bypass exception: direct 1-hop timed out while local->first-hop succeeded and 2-hop bridge reached exit.
    (None, None, true)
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
        throughput_error: None,
        observed_exit_ip: None,
        score: 0,
    }
}

fn format_path_hops(path: &CompiledPath) -> String {
    if path.hops.is_empty() {
        "本机直连".to_owned()
    } else {
        path.hops
            .iter()
            .map(|h| h.display_name.as_str())
            .collect::<Vec<_>>()
            .join(" → ")
    }
}

pub(crate) fn make_progress(
    exit_id: &str,
    stage: ScanStage,
    completed: u32,
    total: u32,
    current_label: &str,
    skipped_unreachable_relays: usize,
) -> ScanProgress {
    ScanProgress {
        exit_id: exit_id.to_owned(),
        stage,
        completed,
        total,
        current_label: current_label.to_owned(),
        skipped_unreachable_relays: u32::try_from(skipped_unreachable_relays).unwrap_or(u32::MAX),
    }
}
