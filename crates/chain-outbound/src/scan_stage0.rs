use crate::compiler::CompiledExitInfo;
use crate::gateway::MihomoGateway;
use crate::scan_types::{ScanProgress, ScanStage};
use futures::stream::{self, StreamExt as _};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio_util::sync::CancellationToken;

const STAGE0_TIMEOUT_MS: u32 = 1_200;
const SCAN_CONCURRENCY: usize = 24;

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
            *counts
                .entry((first.source_id.clone(), first.fingerprint.clone()))
                .or_insert(0) += 1;
        }
    }

    let mut seen = HashSet::new();
    let mut relays = Vec::new();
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
    let completed = AtomicU32::new(0);
    on_progress(make_progress(
        &info.exit_id,
        ScanStage::Precheck,
        0,
        total,
        "并发预检首跳",
        0,
    ));

    let mut unreachable = HashSet::new();
    let mut s = stream::iter(relays)
        .map(|(key, proxy_name, label)| async move {
            let ok = gateway
                .delay_proxy(&proxy_name, target_url, STAGE0_TIMEOUT_MS)
                .await
                .is_ok();
            (key, label, ok)
        })
        .buffer_unordered(SCAN_CONCURRENCY);

    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => return (unreachable, true),
            item = s.next() => item,
        };
        let Some((key, label, ok)) = next else {
            break;
        };
        if !ok {
            unreachable.insert(key);
        }
        let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
        on_progress(make_progress(
            &info.exit_id,
            ScanStage::Precheck,
            done.min(total),
            total,
            &label,
            unreachable.len(),
        ));
    }
    (unreachable, false)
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
