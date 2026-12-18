use crate::dag::CompiledPath;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::guard::{Clock, ExitGuardEngine, MihomoGateway};
use crate::history::TimeSlot;
use crate::scan_types::BudgetStatusView;
use crate::telemetry::ExitRuntimeState;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use tokio::sync::Mutex;

const BYTES_PER_MIB: u64 = 1024 * 1024;
const SECS_PER_DAY: u64 = 86_400;

#[derive(Debug, Default, Clone)]
pub(crate) struct PathHistory {
    pub outcomes: VecDeque<bool>,
    pub throughputs: VecDeque<u32>,
    pub ttfbs: VecDeque<u32>,
    pub consecutive_wins: u32,
}

impl PathHistory {
    pub(crate) fn record_with_ttfb(&mut self, ok: bool, throughput_kbps: u32, ttfb_ms: u32) {
        if self.outcomes.len() >= 5 {
            self.outcomes.pop_front();
        }
        self.outcomes.push_back(ok);
        if ok {
            if self.throughputs.len() >= 5 {
                self.throughputs.pop_front();
            }
            self.throughputs.push_back(throughput_kbps);
            if ttfb_ms > 0 {
                if self.ttfbs.len() >= 5 {
                    self.ttfbs.pop_front();
                }
                self.ttfbs.push_back(ttfb_ms);
            }
        }
    }

    pub(crate) fn success_pct(&self) -> u64 {
        if self.outcomes.is_empty() {
            return 100;
        }
        let wins = self.outcomes.iter().filter(|&&ok| ok).count() as u64;
        (wins * 100) / (self.outcomes.len() as u64)
    }

    pub(crate) fn median_throughput_kbps(&self) -> u32 {
        median_u32(&self.throughputs)
    }

    pub(crate) fn median_ttfb_ms(&self) -> u32 {
        median_u32(&self.ttfbs)
    }
}

fn median_u32(values: &VecDeque<u32>) -> u32 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted: Vec<u32> = values.iter().copied().collect();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

#[derive(Debug, Default, Clone)]
pub(crate) struct ExitRankerState {
    pub histories: HashMap<String, PathHistory>,
    pub pinned_challenger: Option<String>,
    pub exploration_cursor: usize,
    pub backoff_step: usize,
    pub next_rank_ts: u64,
    pub next_keepwarm_ts: u64,
    pub cooldown_until_ts: u64,
    pub last_time_slot: Option<TimeSlot>,
    pub bottleneck_detected: bool,
    pub passive_degrade_streak: u8,
    pub last_passive_wakeup_ts: u64,
}

#[derive(Debug, Default)]
pub(crate) struct BudgetLedger {
    day_bucket: u64,
    global_used_bytes: u64,
    per_exit_used_bytes: HashMap<String, u64>,
}

impl BudgetLedger {
    fn rollover_if_needed(&mut self, now_secs: u64) {
        let day = now_secs / SECS_PER_DAY;
        if day != self.day_bucket {
            self.day_bucket = day;
            self.global_used_bytes = 0;
            self.per_exit_used_bytes.clear();
        }
    }

    pub(crate) fn can_spend(&mut self, exit_id: &str, now_secs: u64, per_exit_mb: u32, global_mb: u32) -> bool {
        self.rollover_if_needed(now_secs);
        let exit_limit = u64::from(per_exit_mb).saturating_mul(BYTES_PER_MIB);
        let global_limit = u64::from(global_mb).saturating_mul(BYTES_PER_MIB);
        let exit_used = self.per_exit_used_bytes.get(exit_id).copied().unwrap_or(0);
        exit_used < exit_limit && self.global_used_bytes < global_limit
    }

    pub(crate) fn record_spend(&mut self, exit_id: &str, now_secs: u64, bytes: u64) {
        self.rollover_if_needed(now_secs);
        self.global_used_bytes = self.global_used_bytes.saturating_add(bytes);
        let entry = self.per_exit_used_bytes.entry(exit_id.to_owned()).or_insert(0);
        *entry = entry.saturating_add(bytes);
    }

    pub(crate) fn status(&mut self, now_secs: u64, per_exit_mb: u32, global_mb: u32) -> BudgetStatusView {
        self.rollover_if_needed(now_secs);
        BudgetStatusView {
            per_exit_used_bytes: self.per_exit_used_bytes.clone(),
            per_exit_limit_bytes: u64::from(per_exit_mb).saturating_mul(BYTES_PER_MIB),
            global_used_bytes: self.global_used_bytes,
            global_limit_bytes: u64::from(global_mb).saturating_mul(BYTES_PER_MIB),
        }
    }
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn active_exit_ids_snapshot(&self) -> BTreeSet<String> {
        self.active_exit_ids.read().await.clone()
    }

    pub async fn budget_status(&self) -> BudgetStatusView {
        let probe = self.probe.read().await.clone();
        let now = self.clock.now_unix_secs();
        self.budget
            .lock()
            .await
            .status(now, probe.per_exit_daily_budget_mb, probe.global_daily_budget_mb)
    }

    pub async fn seed_budget_spend_for_test(&self, exit_id: &str, bytes: u64) {
        let now = self.clock.now_unix_secs();
        self.budget.lock().await.record_spend(exit_id, now, bytes);
    }

    pub async fn refresh_dynamic_active_set(&self) -> BTreeSet<String> {
        let mut combined = self.static_active_exit_ids.read().await.clone();
        if let Some(inspected) = self.inspected_exit_id.read().await.as_ref()
            && self.exits.read().await.contains_key(inspected)
        {
            combined.insert(inspected.clone());
        }
        if let Ok(Some(selected)) = self.gateway.get_group_selected("GLOBAL").await
            && let Some(exit_id) = parse_selector_exit_id(&selected)
        {
            combined.insert(exit_id);
        }

        *self.active_exit_ids.write().await = combined.clone();
        let handles: Vec<(String, Arc<Mutex<crate::supervisor::ExitGuardState>>)> = self
            .exits
            .read()
            .await
            .iter()
            .map(|(id, lock)| (id.clone(), Arc::clone(lock)))
            .collect();

        let mut changed = false;
        for (id, lock) in handles {
            let is_now_active = combined.contains(&id);
            let mut state = lock.lock().await;
            if !state.info.healthy || state.info.paused {
                drop(state);
                continue;
            }
            if is_now_active && matches!(state.telemetry.state, ExitRuntimeState::Dormant) {
                state.telemetry.state = ExitRuntimeState::ColdStart;
                state.ranker.next_rank_ts = 0;
                state.telemetry.message = Some("Activated exit; scheduled initial shortlist check".to_owned());
                changed = true;
            } else if !is_now_active
                && !matches!(
                    state.telemetry.state,
                    ExitRuntimeState::Dormant | ExitRuntimeState::Frozen { .. }
                )
            {
                state.telemetry.state = ExitRuntimeState::Dormant;
                state.telemetry.message = Some("Standby; low-frequency liveness only".to_owned());
                changed = true;
            }
            drop(state);
        }
        if changed {
            self.bump_revision();
        }
        combined
    }
}

pub(crate) fn format_path_label(path: &CompiledPath) -> String {
    if path.hops.is_empty() {
        "DIRECT".to_owned()
    } else {
        path.hops
            .iter()
            .map(|h| h.display_name.clone())
            .collect::<Vec<_>>()
            .join("→")
    }
}

pub(crate) fn apply_slot_transition(ranker: &mut ExitRankerState, slot: TimeSlot, now: u64) -> bool {
    match ranker.last_time_slot {
        None => {
            ranker.last_time_slot = Some(slot);
            false
        }
        Some(prev) if prev != slot => {
            ranker.last_time_slot = Some(slot);
            ranker.backoff_step = 0;
            ranker.next_rank_ts = if slot == TimeSlot::T3 {
                now.saturating_add(600)
            } else {
                now
            };
            slot == TimeSlot::T3
        }
        _ => false,
    }
}

fn parse_selector_exit_id(obj: &str) -> Option<String> {
    obj.strip_prefix(RESERVED_OBJECT_PREFIX)
        .and_then(|rest| rest.strip_suffix(".sel"))
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}
