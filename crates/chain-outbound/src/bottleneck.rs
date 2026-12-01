use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExitBottleneckHint {
    pub detected: bool,
    pub ceiling_kbps: u32,
    pub distinct_entries_sampled: u32,
    pub reason: String,
}

#[must_use]
pub fn detect_exit_bottleneck(samples: &[(String, u32)]) -> Option<ExitBottleneckHint> {
    let mut per_entry: HashMap<&str, u32> = HashMap::new();
    for (entry, tp) in samples {
        if entry.is_empty() || *tp == 0 {
            continue;
        }
        per_entry
            .entry(entry.as_str())
            .and_modify(|prev| {
                if *tp > *prev {
                    *prev = *tp;
                }
            })
            .or_insert(*tp);
    }

    if per_entry.len() < 3 {
        return None;
    }

    let mut vals: Vec<u32> = per_entry.values().copied().collect();
    vals.sort_unstable();
    let min_tp = vals[0];
    let max_tp = vals[vals.len() - 1];
    let median_tp = vals[vals.len() / 2];

    if max_tp > 0 && u64::from(max_tp - min_tp) * 100 <= u64::from(max_tp) * 15 {
        let distinct_entries_sampled = u32::try_from(vals.len()).unwrap_or(u32::MAX);
        return Some(ExitBottleneckHint {
            detected: true,
            ceiling_kbps: median_tp,
            distinct_entries_sampled,
            reason: format!(
                "检测到 {distinct_entries_sampled} 个不同入口均收敛于约 {median_tp} Kbps，瓶颈位于固定出口侧，已自动降频保活以节省测速流量"
            ),
        });
    }
    None
}

pub(crate) fn refresh_exit_bottleneck(state: &mut crate::supervisor::ExitGuardState) {
    let samples: Vec<(String, u32)> = state
        .info
        .paths
        .iter()
        .filter_map(|p| {
            let hist = state.ranker.histories.get(&p.path_id)?;
            let sr = hist.success_pct();
            let tp = hist.median_throughput_kbps();
            (sr >= 85 && tp > 0 && !p.entry_domain.is_empty()).then(|| (p.entry_domain.clone(), tp))
        })
        .collect();
    let hint = detect_exit_bottleneck(&samples);
    state.ranker.bottleneck_detected = hint.as_ref().is_some_and(|h| h.detected);
    state.telemetry.bottleneck_hint = hint;
}
