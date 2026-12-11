#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![deny(unused_must_use)]

pub mod asset;
pub mod bottleneck;
pub mod budget;
pub mod compiler;
pub mod custom_groups;
pub mod dag;
pub mod dns;
pub mod emit;
pub mod error;
pub mod fingerprint;
pub mod gateway;
pub mod graph_compile;
pub mod graph_validate;
pub mod guard;
pub mod history;
mod history_engine;
pub mod history_filter;
pub mod initial_probe;
pub mod ip_verify;
pub mod model;
pub mod pool_expand;
pub mod pool_slots;
pub mod prober;
pub mod prune;
pub mod ranker;
pub mod rebind;
pub mod reoptimize;
pub mod routing_model;
pub mod rules;
pub mod scan_stage1;
pub mod scan_types;
pub mod state_sync;
pub mod supervisor;
pub mod telemetry;

pub use asset::{AssetPool, GroupCapsuleSummary, PhysicalNode, SubscriptionAsset, SubscriptionSummary};
pub use bottleneck::{ExitBottleneckHint, detect_exit_bottleneck};
pub use compiler::{CompilationOutput, CompiledExitInfo, compile_mode_2a, compile_workspace};
pub use dag::{CompiledPath, validate_exit_dag, validate_exit_dag_with_pool};
pub use dns::overlay_compiled_mapping;
pub use error::ChainError;
pub use fingerprint::compute_proxy_fingerprint;
pub use gateway::PassivePathTraffic;
pub use guard::{Clock, ExitGuardEngine, MihomoGateway, SystemClock};
pub use history::{HistoryStore, PathPriorRecord, TimeSlot, compute_env_fingerprint};
pub use model::{
    ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, CustomProxyGroup,
    CustomProxyGroupType, DirectToExitPolicy, FailPolicy, GraphEndpoint, Layer1Claim, Layer2Engine, ManualEdgePriority,
    ManualGraphEdge, ManualPathMode, ManualPathSpec, ManualRouteConfig, NodeRef, OutboundTarget, ProbeSettings,
    RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode, ServicePackId, WorkbenchBoard,
    default_cn_direct_rules,
};
pub use prober::{run_manual_funnel_scan, run_manual_funnel_scan_with_progress};
pub use prune::{build_exit_paths, build_exit_paths_with_excludes};
pub use rebind::{parse_workspace_yaml_with_migration, rebind_workspace};
pub use scan_types::{BudgetStatusView, ManualScanReport, PathScanEntry, ScanProgress, ScanStage, ThroughputSample};
pub use supervisor::GuardSupervisor;
pub use telemetry::{
    AlertSeverity, CompileAlert, ExitIpCheckResult, ExitRuntimeState, ExitTelemetry, FreezeReason, GlobalBypassWarning,
    PathOrigin,
};
