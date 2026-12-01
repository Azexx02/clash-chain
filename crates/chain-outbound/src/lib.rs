#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![deny(unused_must_use)]

pub mod asset;
pub mod bottleneck;
pub mod budget;
pub mod compiler;
pub mod dag;
pub mod emit;
pub mod error;
pub mod fingerprint;
pub mod gateway;
pub mod guard;
pub mod history;
pub mod model;
pub mod prober;
pub mod prune;
pub mod ranker;
pub mod rebind;
pub mod rules;
pub mod scan_types;
pub mod supervisor;
pub mod telemetry;

pub use asset::{AssetPool, GroupCapsuleSummary, PhysicalNode, SubscriptionAsset, SubscriptionSummary};
pub use bottleneck::{ExitBottleneckHint, detect_exit_bottleneck};
pub use compiler::{CompilationOutput, CompiledExitInfo, compile_mode_2a, compile_workspace};
pub use dag::{CompiledPath, validate_exit_dag, validate_exit_dag_with_pool};
pub use error::ChainError;
pub use fingerprint::compute_proxy_fingerprint;
pub use guard::{Clock, ExitGuardEngine, MihomoGateway, SystemClock};
pub use history::{HistoryStore, PathPriorRecord, TimeSlot, compute_env_fingerprint};
pub use model::{
    ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, DirectToExitPolicy,
    FailPolicy, Layer1Claim, Layer2Engine, ManualPathSpec, ManualRouteConfig, NodeRef, OutboundTarget, ProbeSettings,
    RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode, ServicePackId,
};
pub use prober::run_manual_funnel_scan;
pub use prune::build_exit_paths;
pub use rebind::{parse_workspace_yaml_with_migration, rebind_workspace};
pub use scan_types::{BudgetStatusView, ManualScanReport, PathScanEntry, ThroughputSample};
pub use supervisor::GuardSupervisor;
pub use telemetry::{
    AlertSeverity, CompileAlert, ExitIpCheckResult, ExitRuntimeState, ExitTelemetry, FreezeReason, GlobalBypassWarning,
    PathOrigin,
};
