use crate::cluster::path_cluster_key;
use crate::cluster_probe::{drain_top_alive_clusters, partition_by_cluster, take_scout_wave};
use crate::dag::CompiledPath;
use crate::gateway::MihomoGateway;
use crate::model::ProbeSettings;
use crate::scan_stage0::make_progress;
use crate::scan_types::{PathScanEntry, ScanProgress, ScanStage};
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio_util::sync::CancellationToken;

const STAGE1A_TIMEOUT_MS: u32 = 1_800;
const SCAN_CONCURRENCY: usize = 24;
const CLUSTER_DOUBLE_SCOUT_MIN: usize = 3;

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
    let skipped = unreachable_first_hops.len();
    let total = u32::try_from(paths.len()).unwrap_or(u32::MAX);
    let completed = AtomicU32::new(0);

    let mut entries = Vec::with_capacity(paths.len());
    let mut one_hop_rtts: HashMap<(String, String), u32> = HashMap::new();
    let mut phase_a_live: Vec<(usize, &CompiledPath)> = Vec::new();
    let mut phase_b_live: Vec<(usize, &CompiledPath)> = Vec::new();

    for (idx, path) in paths.iter().enumerate() {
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
            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(make_progress(
                exit_id,
                ScanStage::Stage1,
                done,
                total,
                &format_path_hops(path),
                skipped,
            ));
        } else if path.hops.len() <= 1 {
            phase_a_live.push((idx, path));
        } else {
            phase_b_live.push((idx, path));
        }
    }

    let (phase_a_rtts, a_cancelled) = probe_phase1a_clustered(
        exit_id,
        paths,
        phase_a_live.clone(),
        gateway,
        target_url,
        &completed,
        total,
        skipped,
        cancel,
        on_progress,
    )
    .await;
    if a_cancelled {
        return (entries, true);
    }

    for (_, path) in phase_a_live {
        match phase_a_rtts.get(&path.path_id) {
            Some(Ok(rtt_ms)) => {
                if let [hop1] = path.hops.as_slice() {
                    one_hop_rtts.insert((hop1.source_id.clone(), hop1.fingerprint.clone()), *rtt_ms);
                }
                entries.push(make_stage1_entry(path, Some(*rtt_ms), None, None, None, false));
            }
            Some(Err(reason)) => entries.push(make_stage1_entry(path, None, None, None, Some(reason.clone()), false)),
            None => entries.push(make_stage1_entry(
                path,
                None,
                None,
                None,
                Some("Stage 1 HTTP 204 timeout".to_owned()),
                false,
            )),
        }
    }

    let timeout_2hop = probe.max_2hop_rtt_ms.saturating_add(500).clamp(1_200, 2_200);
    let (phase_b_rtts, b_cancelled) = probe_paths_concurrent(
        exit_id,
        &phase_b_live,
        gateway,
        target_url,
        timeout_2hop,
        &completed,
        total,
        skipped,
        cancel,
        on_progress,
    )
    .await;
    if b_cancelled {
        return (entries, true);
    }

    for (_, path) in phase_b_live {
        let rtt = phase_b_rtts.get(&path.path_id).copied().flatten();
        let single = path.hops.first().and_then(|h1| {
            one_hop_rtts
                .get(&(h1.source_id.clone(), h1.fingerprint.clone()))
                .copied()
        });
        let (detour, reason, bypass) = evaluate_2hop_stage1(rtt, single, probe);
        entries.push(make_stage1_entry(path, rtt, single, detour, reason, bypass));
    }
    (entries, false)
}

#[allow(clippy::too_many_arguments)]
async fn probe_phase1a_clustered<G: MihomoGateway>(
    exit_id: &str,
    all_paths: &[CompiledPath],
    items: Vec<(usize, &CompiledPath)>,
    gateway: &G,
    target_url: &str,
    completed: &AtomicU32,
    total: u32,
    skipped: usize,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> (HashMap<String, Result<u32, String>>, bool) {
    let mut out: HashMap<String, Result<u32, String>> = HashMap::new();
    let mut parts = partition_by_cluster(items, all_paths, |(idx, _)| *idx);
    let (wave1, _) = take_scout_wave(&mut parts, CLUSTER_DOUBLE_SCOUT_MIN, 2);

    let (w1_res, cancelled) = probe_paths_concurrent(
        exit_id,
        &wave1,
        gateway,
        target_url,
        STAGE1A_TIMEOUT_MS,
        completed,
        total,
        skipped,
        cancel,
        on_progress,
    )
    .await;
    if cancelled {
        return (out, true);
    }

    let mut alive_rtts = Vec::new();
    for (_, p) in wave1 {
        if let Some(Some(rtt)) = w1_res.get(&p.path_id) {
            alive_rtts.push((*rtt, path_cluster_key(p)));
            out.insert(p.path_id.clone(), Ok(*rtt));
        } else {
            out.insert(p.path_id.clone(), Err("Stage 1 HTTP 204 timeout".to_owned()));
        }
    }

    let (wave2, pruned) = drain_top_alive_clusters(&mut parts, alive_rtts, None);
    for (_, p) in pruned {
        out.insert(p.path_id.clone(), Err("同入口簇双探针不可达，已跳过".to_owned()));
        let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
        on_progress(make_progress(
            exit_id,
            ScanStage::Stage1,
            done.min(total),
            total,
            &format_path_hops(p),
            skipped,
        ));
    }
    if !wave2.is_empty() {
        let (w2_res, cancelled2) = probe_paths_concurrent(
            exit_id,
            &wave2,
            gateway,
            target_url,
            STAGE1A_TIMEOUT_MS,
            completed,
            total,
            skipped,
            cancel,
            on_progress,
        )
        .await;
        if cancelled2 {
            return (out, true);
        }
        for (_, p) in wave2 {
            match w2_res.get(&p.path_id).copied().flatten() {
                Some(rtt) => {
                    out.insert(p.path_id.clone(), Ok(rtt));
                }
                None => {
                    out.insert(p.path_id.clone(), Err("Stage 1 HTTP 204 timeout".to_owned()));
                }
            }
        }
    }
    (out, false)
}

#[allow(clippy::too_many_arguments)]
async fn probe_paths_concurrent<G: MihomoGateway>(
    exit_id: &str,
    items: &[(usize, &CompiledPath)],
    gateway: &G,
    target_url: &str,
    timeout_ms: u32,
    completed: &AtomicU32,
    total: u32,
    skipped: usize,
    cancel: &CancellationToken,
    on_progress: &(impl Fn(ScanProgress) + Send + Sync),
) -> (HashMap<String, Option<u32>>, bool) {
    let mut out = HashMap::with_capacity(items.len());
    if items.is_empty() {
        return (out, false);
    }
    let jobs: Vec<(String, String, String)> = items
        .iter()
        .map(|(_, p)| (p.path_id.clone(), p.obj_name.clone(), format_path_hops(p)))
        .collect();
    let url = target_url.to_owned();
    let mut s = stream::iter(jobs)
        .map(|(path_id, obj_name, label)| {
            let u = url.clone();
            async move {
                let rtt = gateway.delay_proxy(&obj_name, &u, timeout_ms).await.ok();
                (path_id, label, rtt)
            }
        })
        .buffer_unordered(SCAN_CONCURRENCY);

    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => return (out, true),
            item = s.next() => item,
        };
        let Some((path_id, label, rtt)) = next else { break };
        out.insert(path_id, rtt);
        let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
        on_progress(make_progress(
            exit_id,
            ScanStage::Stage1,
            done.min(total),
            total,
            &label,
            skipped,
        ));
    }
    (out, false)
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
