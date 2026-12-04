use crate::dag::CompiledPath;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::guard::{Clock, ExitGuardEngine, MihomoGateway};
use crate::history::TimeSlot;
use crate::history_filter::{MeasuredOutcome, detect_bulk_timeout_sources, should_discard_round_offline};
use crate::model::ProbeSettings;
use crate::scan_types::BudgetStatusView;
use crate::supervisor::ExitGuardState;
use crate::telemetry::{ExitRuntimeState, PathOrigin};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use tokio::sync::Mutex;

const BYTES_PER_MIB: u64 = 1024 * 1024;
const SECS_PER_DAY: u64 = 86_400;

#[derive(Debug, Default, Clone)]
pub(crate) struct PathHistory {
    pub outcomes: VecDeque<bool>,
    pub throughputs: VecDeque<u32>,
    pub consecutive_wins: u32,
}

impl PathHistory {
    pub(crate) fn record(&mut self, ok: bool, throughput_kbps: u32) {
        if self.outcomes.len() >= 5 {
            self.outcomes.pop_front();
        }
        self.outcomes.push_back(ok);
        if ok {
            if self.throughputs.len() >= 5 {
                self.throughputs.pop_front();
            }
            self.throughputs.push_back(throughput_kbps);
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
        if self.throughputs.is_empty() {
            return 0;
        }
        let mut sorted: Vec<u32> = self.throughputs.iter().copied().collect();
        sorted.sort_unstable();
        sorted[sorted.len() / 2]
    }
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
        if let Ok(Some(selected)) = self.gateway.get_group_selected("GLOBAL").await
            && let Some(exit_id) = parse_selector_exit_id(&selected)
        {
            combined.insert(exit_id);
        }

        *self.active_exit_ids.write().await = combined.clone();
        let handles: Vec<(String, Arc<Mutex<ExitGuardState>>)> = self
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
                state.telemetry.message = Some("Unselected; returned to Dormant (zero probing)".to_owned());
                changed = true;
            }
            drop(state);
        }
        if changed {
            self.bump_revision();
        }
        combined
    }

    pub(crate) async fn run_keepwarm_probes(&self, state: &ExitGuardState, probe: &ProbeSettings) {
        let target_url = probe
            .targets
            .first()
            .map_or("https://cp.cloudflare.com/generate_204", String::as_str);
        for path in state
            .info
            .paths
            .iter()
            .filter(|p| matches!(p.origin, PathOrigin::ManualBackup | PathOrigin::Auto2Hop))
            .take(4)
        {
            let _ = self.gateway.delay_proxy(&path.obj_name, target_url, 5_000).await;
        }
    }

    pub(crate) async fn measure_shortlist_paths(
        &self,
        exit_id: &str,
        state: &mut ExitGuardState,
        probe: &ProbeSettings,
        shortlist: &[CompiledPath],
        active: &CompiledPath,
        now: u64,
    ) {
        let max_bytes = usize::try_from(probe.max_download_kb)
            .unwrap_or(1024)
            .saturating_mul(1024);
        let mut outcomes = Vec::with_capacity(shortlist.len());
        for path in shortlist {
            let can_spend = self.budget.lock().await.can_spend(
                exit_id,
                now,
                probe.per_exit_daily_budget_mb,
                probe.global_daily_budget_mb,
            );
            if !can_spend {
                break;
            }
            match self
                .gateway
                .measure_throughput(
                    &path.obj_name,
                    &probe.throughput_probe_url,
                    probe.probe_duration_ms,
                    max_bytes,
                )
                .await
            {
                Ok(sample) => {
                    self.budget
                        .lock()
                        .await
                        .record_spend(exit_id, now, sample.bytes_transferred);
                    if path.path_id == active.path_id {
                        state.telemetry.last_throughput_kbps = Some(sample.throughput_kbps);
                    }
                    outcomes.push(MeasuredOutcome {
                        path: path.clone(),
                        ok: true,
                        throughput_kbps: sample.throughput_kbps,
                        ttfb_ms: sample.ttfb_ms,
                        observed_ip: state.telemetry.observed_exit_ip.clone(),
                    });
                }
                Err(_) => outcomes.push(MeasuredOutcome {
                    path: path.clone(),
                    ok: false,
                    throughput_kbps: 0,
                    ttfb_ms: 0,
                    observed_ip: None,
                }),
            }
        }

        if outcomes.is_empty() {
            return;
        }
        if should_discard_round_offline(self.gateway.as_ref(), &outcomes, probe).await {
            state.telemetry.message = Some("Local network offline; skipped stability history recording".to_owned());
            return;
        }

        let bulk_failed_sources = detect_bulk_timeout_sources(Arc::clone(&self.gateway), state, &outcomes, probe).await;
        for outcome in outcomes {
            let masked_by_bulk = !outcome.ok
                && outcome
                    .path
                    .hops
                    .iter()
                    .any(|hop| bulk_failed_sources.contains(&hop.source_id));
            if masked_by_bulk {
                continue;
            }
            state
                .ranker
                .histories
                .entry(outcome.path.path_id.clone())
                .or_default()
                .record(outcome.ok, outcome.throughput_kbps);
            self.record_l3_sample(
                &state.info.exit_fingerprint,
                &outcome.path.path_id,
                outcome.ok,
                outcome.throughput_kbps,
                outcome.ttfb_ms,
                outcome.observed_ip.as_deref(),
                now,
            )
            .await;
        }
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
