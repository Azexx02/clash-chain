use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::telemetry::PathOrigin;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use specta::Type;
use std::collections::HashMap;

pub const EWMA_ALPHA: f64 = 0.3;
pub const HALF_LIFE_SECS: f64 = 14.0 * 86_400.0;
const MAX_ENV_ENTRIES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "UPPERCASE")]
pub enum TimeSlot {
    T0,
    T1,
    T2,
    T3,
}

impl TimeSlot {
    #[must_use]
    pub const fn from_hour(hour: u8) -> Self {
        match hour {
            1..=6 => Self::T0,
            7..=12 => Self::T1,
            13..=18 => Self::T2,
            _ => Self::T3,
        }
    }

    #[must_use]
    pub fn from_unix_and_offset(unix_secs: u64, utc_offset_secs: i32) -> Self {
        let shifted = i64::try_from(unix_secs)
            .unwrap_or(i64::MAX / 2)
            .saturating_add(i64::from(utc_offset_secs));
        let sec_of_day = shifted.rem_euclid(86_400);
        let hour = u8::try_from(sec_of_day / 3600).unwrap_or(0);
        Self::from_hour(hour)
    }
}

#[must_use]
pub fn compute_env_fingerprint(network_id: &str, exit_fingerprint: &str) -> String {
    let payload = format!("v1|{network_id}|{exit_fingerprint}");
    let digest = Sha256::digest(payload.as_bytes());
    hex::encode(&digest[..16])
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathPriorRecord {
    pub ewma_success: f64,
    pub ewma_throughput_kbps: f64,
    pub ewma_ttfb_ms: f64,
    pub sample_count: u32,
    pub last_seen_ts: u64,
    pub observed_exit_ip: Option<String>,
}

impl PathPriorRecord {
    pub fn record(&mut self, ok: bool, throughput_kbps: u32, ttfb_ms: u32, observed_ip: Option<&str>, now: u64) {
        let success_sample = if ok { 1.0 } else { 0.0 };
        if self.sample_count == 0 {
            self.ewma_success = success_sample;
            if ok {
                self.ewma_throughput_kbps = f64::from(throughput_kbps);
                self.ewma_ttfb_ms = f64::from(ttfb_ms);
            }
        } else {
            self.ewma_success = EWMA_ALPHA * success_sample + (1.0 - EWMA_ALPHA) * self.ewma_success;
            if ok {
                if self.ewma_throughput_kbps <= 0.0 {
                    self.ewma_throughput_kbps = f64::from(throughput_kbps);
                    self.ewma_ttfb_ms = f64::from(ttfb_ms);
                } else {
                    self.ewma_throughput_kbps =
                        EWMA_ALPHA * f64::from(throughput_kbps) + (1.0 - EWMA_ALPHA) * self.ewma_throughput_kbps;
                    self.ewma_ttfb_ms = EWMA_ALPHA * f64::from(ttfb_ms) + (1.0 - EWMA_ALPHA) * self.ewma_ttfb_ms;
                }
            }
        }
        self.sample_count = self.sample_count.saturating_add(1);
        self.last_seen_ts = now;
        if let Some(ip) = observed_ip {
            self.observed_exit_ip = Some(ip.to_owned());
        }
    }

    #[must_use]
    pub fn decayed_score(&self, now: u64) -> f64 {
        if self.sample_count == 0 {
            return 0.0;
        }
        let age_secs = now.saturating_sub(self.last_seen_ts) as f64;
        let decay = 0.5_f64.powf(age_secs / HALF_LIFE_SECS);
        let ttfb_factor = 1.0 / (1.0 + (self.ewma_ttfb_ms / 2000.0));
        self.ewma_success.max(0.0) * self.ewma_throughput_kbps.max(0.0) * decay * ttfb_factor
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvHistoryBucket {
    pub slots: HashMap<TimeSlot, HashMap<String, PathPriorRecord>>,
    pub all_day: HashMap<String, PathPriorRecord>,
    pub last_updated_ts: u64,
    #[serde(default)]
    pub anchor_utc_offset_secs: Option<i32>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStore {
    pub envs: HashMap<String, EnvHistoryBucket>,
}

impl HistoryStore {
    #[allow(clippy::too_many_arguments)]
    pub fn record_sample(
        &mut self,
        env_fp: &str,
        slot: TimeSlot,
        path_id: &str,
        ok: bool,
        throughput_kbps: u32,
        ttfb_ms: u32,
        observed_ip: Option<&str>,
        now: u64,
    ) {
        self.record_sample_with_offset(
            env_fp,
            slot,
            None,
            path_id,
            ok,
            throughput_kbps,
            ttfb_ms,
            observed_ip,
            now,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_sample_with_offset(
        &mut self,
        env_fp: &str,
        slot: TimeSlot,
        utc_offset_secs: Option<i32>,
        path_id: &str,
        ok: bool,
        throughput_kbps: u32,
        ttfb_ms: u32,
        observed_ip: Option<&str>,
        now: u64,
    ) {
        if !self.envs.contains_key(env_fp)
            && self.envs.len() >= MAX_ENV_ENTRIES
            && let Some(oldest_key) = self
                .envs
                .iter()
                .min_by_key(|(_, b)| b.last_updated_ts)
                .map(|(k, _)| k.clone())
        {
            self.envs.remove(&oldest_key);
        }

        let bucket = self.envs.entry(env_fp.to_owned()).or_default();
        if bucket.anchor_utc_offset_secs.is_none() {
            bucket.anchor_utc_offset_secs = utc_offset_secs;
        }
        bucket.last_updated_ts = now;
        bucket
            .slots
            .entry(slot)
            .or_default()
            .entry(path_id.to_owned())
            .or_default()
            .record(ok, throughput_kbps, ttfb_ms, observed_ip, now);
        bucket
            .all_day
            .entry(path_id.to_owned())
            .or_default()
            .record(ok, throughput_kbps, ttfb_ms, observed_ip, now);
    }

    #[must_use]
    pub fn resolve_slot_for_env(
        &self,
        env_fp: &str,
        now_unix_secs: u64,
        current_local_hour: u8,
        current_offset_secs: i32,
    ) -> TimeSlot {
        match self.envs.get(env_fp).and_then(|b| b.anchor_utc_offset_secs) {
            Some(anchor) if anchor != current_offset_secs => TimeSlot::from_unix_and_offset(now_unix_secs, anchor),
            _ => TimeSlot::from_hour(current_local_hour),
        }
    }

    #[must_use]
    pub fn score_for(&self, env_fp: &str, slot: TimeSlot, path_id: &str, now: u64) -> Option<f64> {
        let bucket = self.envs.get(env_fp)?;
        let record = bucket
            .slots
            .get(&slot)
            .and_then(|m| m.get(path_id))
            .or_else(|| bucket.all_day.get(path_id))?;
        Some(record.decayed_score(now))
    }

    #[must_use]
    pub fn rank_candidates(&self, env_fp: &str, slot: TimeSlot, path_ids: &[String], now: u64) -> Vec<(String, f64)> {
        let mut ranked: Vec<(String, f64)> = path_ids
            .iter()
            .filter_map(|id| self.score_for(env_fp, slot, id, now).map(|s| (id.clone(), s)))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked
    }

    #[must_use]
    pub fn best_prior_path(&self, env_fp: &str, slot: TimeSlot, path_ids: &[String], now: u64) -> Option<String> {
        self.rank_candidates(env_fp, slot, path_ids, now)
            .into_iter()
            .find(|(_, score)| *score > 0.0)
            .map(|(id, _)| id)
    }

    pub fn to_json_string(&self) -> Result<String, ChainError> {
        serde_json::to_string_pretty(self).map_err(|source| ChainError::JsonBoundary {
            context: "serializing L3 history store".to_owned(),
            source,
        })
    }

    pub fn from_json_str(raw: &str) -> Result<Self, ChainError> {
        serde_json::from_str(raw).map_err(|source| ChainError::JsonBoundary {
            context: "parsing L3 history store".to_owned(),
            source,
        })
    }
}

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn load_history_store(&self, store: HistoryStore) {
        *self.history.write().await = store;
    }

    pub async fn export_history_store(&self) -> HistoryStore {
        self.history.read().await.clone()
    }

    pub async fn set_network_id(&self, network_id: String) {
        {
            let mut guard = self.network_id.write().await;
            if *guard == network_id {
                return;
            }
            *guard = network_id;
        }
        let handles: Vec<_> = self.exits.read().await.values().cloned().collect();
        let active = self.active_exit_ids.read().await.clone();
        for lock in handles {
            let mut state = lock.lock().await;
            if active.contains(&state.info.exit_id) && state.info.healthy && !state.info.paused {
                state.ranker.next_rank_ts = 0;
            }
        }
        self.bump_revision();
    }

    pub(crate) async fn current_slot_env(&self, exit_fingerprint: &str) -> (TimeSlot, String) {
        let net_id = self.network_id.read().await.clone();
        let env_fp = compute_env_fingerprint(&net_id, exit_fingerprint);
        let slot = self.history.read().await.resolve_slot_for_env(
            &env_fp,
            self.clock.now_unix_secs(),
            self.clock.local_hour(),
            self.clock.utc_offset_secs(),
        );
        (slot, env_fp)
    }

    pub(crate) async fn pick_cold_start_path_idx(&self, info: &CompiledExitInfo) -> usize {
        if matches!(
            info.paths.first().map(|p| p.origin),
            Some(PathOrigin::ManualPrimary | PathOrigin::ManualBackup)
        ) {
            return 0;
        }
        let (slot, env_fp) = self.current_slot_env(&info.exit_fingerprint).await;
        let now = self.clock.now_unix_secs();
        let candidate_ids: Vec<String> = info.paths.iter().map(|p| p.path_id.clone()).collect();
        let best_id = self
            .history
            .read()
            .await
            .best_prior_path(&env_fp, slot, &candidate_ids, now);
        best_id
            .and_then(|id| info.paths.iter().position(|p| p.path_id == id))
            .unwrap_or(0)
    }

    pub(crate) async fn sort_paths_by_prior(&self, paths: &mut [CompiledPath], exit_fingerprint: &str, now: u64) {
        let (slot, env_fp) = self.current_slot_env(exit_fingerprint).await;
        let hist = self.history.read().await;
        paths.sort_by(|a, b| {
            let sa = hist.score_for(&env_fp, slot, &a.path_id, now).unwrap_or(0.0);
            let sb = hist.score_for(&env_fp, slot, &b.path_id, now).unwrap_or(0.0);
            sb.total_cmp(&sa)
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn record_l3_sample(
        &self,
        exit_fingerprint: &str,
        path_id: &str,
        ok: bool,
        throughput_kbps: u32,
        ttfb_ms: u32,
        observed_ip: Option<&str>,
        now: u64,
    ) {
        let (slot, env_fp) = self.current_slot_env(exit_fingerprint).await;
        let offset = self.clock.utc_offset_secs();
        self.history.write().await.record_sample_with_offset(
            &env_fp,
            slot,
            Some(offset),
            path_id,
            ok,
            throughput_kbps,
            ttfb_ms,
            observed_ip,
            now,
        );
    }
}
