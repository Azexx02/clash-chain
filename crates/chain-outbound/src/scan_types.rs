use crate::telemetry::PathOrigin;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ThroughputSample {
    pub ttfb_ms: u32,
    pub throughput_kbps: u32,
    pub bytes_transferred: u64,
    pub elapsed_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PathScanEntry {
    pub path_id: String,
    pub obj_name: String,
    pub origin: PathOrigin,
    pub hops: Vec<String>,
    pub rtt_ms: Option<u32>,
    pub single_hop_rtt_ms: Option<u32>,
    pub detour_ms: Option<i32>,
    pub pruned_reason: Option<String>,
    pub bridge_bypass: bool,
    pub ttfb_ms: Option<u32>,
    pub throughput_kbps: Option<u32>,
    pub observed_exit_ip: Option<String>,
    pub score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ManualScanReport {
    pub exit_id: String,
    pub cancelled: bool,
    pub total_bytes_used: u64,
    pub recommended_path_id: Option<String>,
    pub entries: Vec<PathScanEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PrimaryGroupView {
    pub name: String,
    pub group_type: String,
    pub now: Option<String>,
    pub all: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStatusView {
    pub per_exit_used_bytes: HashMap<String, u64>,
    pub per_exit_limit_bytes: u64,
    pub global_used_bytes: u64,
    pub global_limit_bytes: u64,
}
