use crate::dag::CompiledPath;
use crate::gateway::{MihomoGateway, PassivePathTraffic};
use crate::model::ProbeSettings;
use crate::scoring::effective_path_utility;
use crate::supervisor::ExitGuardState;
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

const OFFLINE_DIRECT_TIMEOUT_MS: u32 = 3_000;
const BULK_TIMEOUT_CONCURRENCY: usize = 12;
const BULK_TIMEOUT_MIN_NODES: usize = 3;
const BULK_TIMEOUT_RATIO_PCT: usize = 80;
const PASSIVE_HEALTHY_HIGH_KBPS: u32 = 12_000;
const PASSIVE_HEALTHY_FLOOR_KBPS: u32 = 4_000;

#[derive(Debug, Clone)]
pub(crate) struct MeasuredOutcome {
    pub path: CompiledPath,
    pub ok: bool,
    pub throughput_kbps: u32,
    pub ttfb_ms: u32,
    pub observed_ip: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassiveTrafficSignal {
    ActiveHealthy { defer_rank: bool },
    DegradedStall,
    Neutral,
}

pub(crate) async fn should_discard_round_offline<G: MihomoGateway>(
    gateway: &G,
    outcomes: &[MeasuredOutcome],
    probe: &ProbeSettings,
) -> bool {
    if !gateway.is_network_online().await {
        return true;
    }
    if outcomes.is_empty() || outcomes.iter().any(|o| o.ok) {
        return false;
    }
    let targets = if probe.targets.is_empty() {
        vec!["https://cp.cloudflare.com/generate_204".to_owned()]
    } else {
        probe.targets.iter().take(2).cloned().collect()
    };
    for url in targets {
        if gateway
            .delay_proxy("DIRECT", &url, OFFLINE_DIRECT_TIMEOUT_MS)
            .await
            .is_ok()
        {
            return false;
        }
    }
    true
}

pub(crate) async fn detect_bulk_timeout_sources<G: MihomoGateway + 'static>(
    gateway: Arc<G>,
    subscription_proxy_map: &HashMap<String, Vec<(String, String)>>,
    relay_proxy_map: &HashMap<(String, String), String>,
    outcomes: &[MeasuredOutcome],
    probe: &ProbeSettings,
) -> HashSet<String> {
    let mut tested_by_source: HashMap<String, HashMap<String, bool>> = HashMap::new();
    for outcome in outcomes {
        for hop in &outcome.path.hops {
            let entry = tested_by_source.entry(hop.source_id.clone()).or_default();
            entry
                .entry(hop.fingerprint.clone())
                .and_modify(|prev| *prev = *prev || outcome.ok)
                .or_insert(outcome.ok);
        }
    }

    let target_url = probe
        .targets
        .first()
        .cloned()
        .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());
    let mut bulk_failed = HashSet::new();

    for (source_id, mut node_results) in tested_by_source {
        if node_results.values().any(|&ok| ok) {
            continue;
        }
        let mut all_candidates: HashMap<String, String> = subscription_proxy_map
            .get(&source_id)
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        if all_candidates.is_empty() {
            for ((src, fp), proxy_name) in relay_proxy_map {
                if src == &source_id {
                    all_candidates.insert(fp.clone(), proxy_name.clone());
                }
            }
        }
        let total_nodes = all_candidates.len().max(node_results.len());
        if total_nodes < BULK_TIMEOUT_MIN_NODES {
            continue;
        }

        // More than 80% timed out requires failed * 100 > total_nodes * 80, so >=20% (div_ceil) healthy disproves bulk outage.
        let healthy_stop_threshold = (total_nodes * (100 - BULK_TIMEOUT_RATIO_PCT)).div_ceil(100).max(1);
        let mut succeeded = node_results.values().filter(|&&ok| ok).count();
        if succeeded >= healthy_stop_threshold {
            continue;
        }

        let untested: Vec<(String, String)> = all_candidates
            .into_iter()
            .filter(|(fp, _)| !node_results.contains_key(fp))
            .collect();
        probe_untested_relays(
            &gateway,
            &target_url,
            untested,
            &mut node_results,
            &mut succeeded,
            healthy_stop_threshold,
        )
        .await;

        let evaluated_total = total_nodes.max(node_results.len());
        let failed = node_results.values().filter(|&&ok| !ok).count();
        if failed * 100 > evaluated_total * BULK_TIMEOUT_RATIO_PCT {
            bulk_failed.insert(source_id);
        }
    }

    bulk_failed
}

async fn probe_untested_relays<G: MihomoGateway + 'static>(
    gateway: &Arc<G>,
    target_url: &str,
    untested: Vec<(String, String)>,
    node_results: &mut HashMap<String, bool>,
    succeeded: &mut usize,
    healthy_stop_threshold: usize,
) {
    if untested.is_empty() {
        return;
    }
    let sem = Arc::new(Semaphore::new(BULK_TIMEOUT_CONCURRENCY));
    let mut set = JoinSet::new();
    for (fp, proxy_name) in untested {
        let gw = Arc::clone(gateway);
        let permit_sem = Arc::clone(&sem);
        let url = target_url.to_owned();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                return (fp, false);
            };
            let ok = gw
                .delay_proxy(&proxy_name, &url, OFFLINE_DIRECT_TIMEOUT_MS)
                .await
                .is_ok();
            (fp, ok)
        });
    }
    while let Some(res) = set.join_next().await {
        let Ok((fp, ok)) = res else {
            continue;
        };
        node_results.insert(fp, ok);
        if ok {
            *succeeded += 1;
            if *succeeded >= healthy_stop_threshold {
                set.abort_all();
                break;
            }
        }
    }
}

pub(crate) async fn verify_baseline_ip_match<G: MihomoGateway>(
    gateway: &G,
    path_obj: &str,
    ip_echo_url: &str,
    baseline: &str,
) -> Option<Result<String, String>> {
    let observed = gateway.fetch_exit_ip(path_obj, ip_echo_url).await.ok()?;
    if observed == baseline {
        Some(Ok(observed))
    } else {
        Some(Err(observed))
    }
}

pub(crate) async fn confirm_ranker_winner_live<G: MihomoGateway>(
    gateway: &G,
    winner: &CompiledPath,
    active: &CompiledPath,
    active_last_rtt: Option<u32>,
    probe: &ProbeSettings,
) -> Option<u32> {
    let target_url = probe
        .targets
        .first()
        .map_or("https://cp.cloudflare.com/generate_204", String::as_str);
    let winner_rtt = gateway
        .delay_proxy(&winner.obj_name, target_url, OFFLINE_DIRECT_TIMEOUT_MS)
        .await
        .ok()?;
    if let Some(active_rtt) = active_last_rtt
        && winner_rtt > (active_rtt.saturating_mul(2)).max(active_rtt.saturating_add(300))
        && gateway
            .delay_proxy(&active.obj_name, target_url, OFFLINE_DIRECT_TIMEOUT_MS)
            .await
            .is_ok()
    {
        return None;
    }
    Some(winner_rtt)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn qualifies_challenger_utility(
    active: &CompiledPath,
    cand: &CompiledPath,
    active_sr: u64,
    active_tp: u32,
    active_ttfb: u32,
    cand_sr: u64,
    cand_tp: u32,
    cand_ttfb: u32,
) -> bool {
    if cand_sr < 95 || cand_tp == 0 {
        return false;
    }
    let active_u = effective_path_utility(active_tp, active_ttfb, active.hops.len());
    let cand_u = effective_path_utility(cand_tp, cand_ttfb, cand.hops.len());
    let reliability_win = active_sr < 85 && cand_u * 100 >= active_u * 70;
    let throughput_win = active_sr >= 85 && cand_u * 100 >= active_u * 130;
    let tier1_failback =
        active.origin == PathOrigin::Auto2Hop && cand.origin == PathOrigin::Auto1Hop && cand_u * 100 >= active_u * 85;
    let custom_restore = matches!(
        active.origin,
        PathOrigin::Auto1Hop | PathOrigin::Auto2Hop | PathOrigin::Direct
    ) && cand.origin == PathOrigin::ManualBackup;
    reliability_win || throughput_win || tier1_failback || custom_restore
}

pub(crate) fn pick_distinct_and_pinned(
    prior_pool: &[CompiledPath],
    candidate_pool: &[CompiledPath],
    pinned_id: Option<&str>,
    used_ids: &mut HashSet<String>,
    used_entries: &mut HashSet<String>,
    picked: &mut Vec<CompiledPath>,
) {
    for path in prior_pool {
        if picked.len() >= 3 {
            break;
        }
        if !used_ids.contains(&path.path_id) && used_entries.insert(path.entry_domain.clone()) {
            used_ids.insert(path.path_id.clone());
            picked.push(path.clone());
        }
    }
    if let Some(pid) = pinned_id
        && let Some(pinned) = candidate_pool.iter().find(|p| p.path_id == pid)
        && used_ids.insert(pinned.path_id.clone())
    {
        picked.push(pinned.clone());
    }
}

pub(crate) fn evaluate_passive_signal(
    state: &mut ExitGuardState,
    active: &CompiledPath,
    traffic: &PassivePathTraffic,
    now: u64,
) -> PassiveTrafficSignal {
    let prev = state.prev_passive.take();
    state.prev_passive = Some((active.obj_name.clone(), traffic.total_download_bytes, now));
    if traffic.active_connections >= 2
        && traffic.stalled_connections >= 2
        && traffic.stalled_connections * 100 >= traffic.active_connections * 30
    {
        return PassiveTrafficSignal::DegradedStall;
    }
    let Some((prev_obj, prev_dl, prev_ts)) = prev else {
        return PassiveTrafficSignal::Neutral;
    };
    if prev_obj != active.obj_name || now <= prev_ts {
        return PassiveTrafficSignal::Neutral;
    }
    let delta_dl = traffic.total_download_bytes.saturating_sub(prev_dl);
    let elapsed = now.saturating_sub(prev_ts);
    if traffic.stalled_connections > 0 || delta_dl < 4_096 {
        return PassiveTrafficSignal::Neutral;
    }
    let mut defer_rank = false;
    if elapsed > 0 && delta_dl >= 32_768 {
        let kbps = u32::try_from(delta_dl.saturating_mul(8) / elapsed.saturating_mul(1_000)).unwrap_or(u32::MAX);
        if kbps > 0 {
            state.telemetry.last_throughput_kbps = Some(kbps);
            let hist_tp = state
                .ranker
                .histories
                .get(&active.path_id)
                .map_or(0, crate::budget::PathHistory::median_throughput_kbps);
            let high_rate = kbps >= PASSIVE_HEALTHY_HIGH_KBPS;
            let matches_hist = hist_tp > 0 && kbps >= PASSIVE_HEALTHY_FLOOR_KBPS && kbps * 10 >= hist_tp * 8;
            defer_rank = elapsed >= 3 && (high_rate || matches_hist);
        }
    }
    let fresh_liveness = state.telemetry.baseline_exit_ip.is_some()
        && state.last_active_rtt_ts.is_some_and(|ts| now.saturating_sub(ts) < 60);
    if fresh_liveness {
        PassiveTrafficSignal::ActiveHealthy { defer_rank }
    } else {
        PassiveTrafficSignal::Neutral
    }
}
