use crate::bottleneck::ExitBottleneckHint;
use crate::history::TimeSlot;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CompileAlert {
    pub code: String,
    pub severity: AlertSeverity,
    pub message: String,
    pub exit_id: Option<String>,
    pub claim_id: Option<String>,
    #[serde(default)]
    pub nav_section: Option<String>,
    #[serde(default)]
    pub board_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GlobalBypassWarning {
    pub active_global_label: String,
    pub bypassed_claim_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FreezeReason {
    ExitUnreachable,
    IpDrift { baseline_ip: String, observed_ip: String },
    NetworkOrRelayDown,
    ExitNodeMissing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExitRuntimeState {
    Dormant,
    ColdStart,
    AutoSteady { active_path_obj: String },
    ManualRunning { active_path_obj: String, degraded: bool },
    Paused,
    Rebuilding,
    Frozen { reason: FreezeReason },
    DegradedGuard { active_path_obj: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PathOrigin {
    ManualPrimary,
    ManualBackup,
    Auto1Hop,
    Auto2Hop,
    Direct,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExitTelemetry {
    pub exit_id: String,
    pub state: ExitRuntimeState,
    pub active_path_id: Option<String>,
    pub active_path_obj: Option<String>,
    pub active_origin: Option<PathOrigin>,
    pub active_hops: Vec<String>,
    pub baseline_exit_ip: Option<String>,
    pub observed_exit_ip: Option<String>,
    pub last_rtt_ms: Option<u32>,
    #[serde(default)]
    pub last_throughput_kbps: Option<u32>,
    #[serde(default)]
    pub shortlist: Vec<String>,
    pub consecutive_failures: u32,
    pub broken_paths: Vec<String>,
    pub last_check_ts: Option<u64>,
    #[serde(default)]
    pub active_time_slot: Option<TimeSlot>,
    #[serde(default)]
    pub bottleneck_hint: Option<ExitBottleneckHint>,
    pub message: Option<String>,
}

impl ExitTelemetry {
    #[must_use]
    pub const fn dormant(exit_id: String) -> Self {
        Self {
            exit_id,
            state: ExitRuntimeState::Dormant,
            active_path_id: None,
            active_path_obj: None,
            active_origin: None,
            active_hops: Vec::new(),
            baseline_exit_ip: None,
            observed_exit_ip: None,
            last_rtt_ms: None,
            last_throughput_kbps: None,
            shortlist: Vec::new(),
            consecutive_failures: 0,
            broken_paths: Vec::new(),
            last_check_ts: None,
            active_time_slot: None,
            bottleneck_hint: None,
            message: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExitIpCheckResult {
    pub exit_id: String,
    pub path_obj: String,
    pub observed_ip: String,
    pub baseline_ip: Option<String>,
    pub matches_baseline: bool,
}
