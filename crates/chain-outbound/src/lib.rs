#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![deny(unused_must_use)]

pub mod asset;
mod asset_groups;
pub mod bottleneck;
pub mod budget;
pub mod cluster;
mod cluster_probe;
pub mod compiler;
pub mod custom_groups;
pub mod dag;
pub mod dns;
pub mod emit;
pub mod error;
mod failover;
mod failover_probe;
pub mod fingerprint;
pub mod gateway;
mod graph_chain;
pub mod graph_compile;
pub mod graph_validate;
pub mod guard;
mod guard_hints;
pub mod history;
mod history_engine;
pub mod history_filter;
pub mod initial_probe;
mod initial_probe_apply;
pub mod ip_verify;
pub mod model;
pub mod pool_expand;
pub mod pool_slots;
pub mod prober;
mod prober_verify;
pub mod prune;
mod prune_2hop;
pub mod ranker;
mod ranker_eval;
mod raw_rule_target;
pub mod rebind;
mod rebind_cleanup;
pub mod reoptimize;
mod reoptimize_probe;
pub mod routine_rule_index;
pub mod routine_rules;
pub mod routine_rules_model;
pub mod routing_model;
pub mod rule_sets;
pub mod rules;
mod scan_stage0;
pub mod scan_stage1;
pub mod scan_types;
pub mod scoring;
mod shortlist;
mod standby_probe;
pub mod state_sync;
pub mod sub_rule_extract;
pub mod supervisor;
pub mod telemetry;

pub use asset::{AssetPool, GroupCapsuleSummary, PhysicalNode, SubscriptionAsset, SubscriptionSummary};
pub use bottleneck::{ExitBottleneckHint, detect_exit_bottleneck};
pub use cluster::CompilePathHints;
pub use compiler::{
    CompilationOutput, CompiledExitInfo, compile_mode_2a, compile_workspace, compile_workspace_with_hints,
};
pub use custom_groups::source_group_target_name;
pub use dag::{CompiledPath, validate_exit_dag, validate_exit_dag_with_pool};
pub use dns::overlay_compiled_mapping;
pub use error::ChainError;
pub use fingerprint::compute_proxy_fingerprint;
pub use gateway::PassivePathTraffic;
pub use guard::{Clock, ExitGuardEngine, MihomoGateway, SystemClock};
pub use history::{HistoryStore, PathPriorRecord, TimeSlot, compute_env_fingerprint};
pub use model::{
    ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, CustomProxyGroup,
    CustomProxyGroupType, DirectToExitPolicy, ExtractedRuleBucket, ExtractedRulesSummary, ExtractedSubscriptionRule,
    FailPolicy, GraphEndpoint, Layer1Claim, Layer2Engine, ManualEdgePriority, ManualGraphEdge, ManualPathMode,
    ManualPathSpec, ManualRouteConfig, NodeRef, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem,
    RelayTierMode, RoutineRuleTarget, RoutingMode, RuleSetBehavior, RuleSetConfig, RuleSetFormat, ServicePackId,
    SpecializedGroupRuleSummary, SubGroupRulePolicy, SubscriptionRulePolicy, SubscriptionRulesPreview, WorkbenchBoard,
    default_cn_direct_rules,
};
pub use prober::{run_manual_funnel_scan, run_manual_funnel_scan_with_progress};
pub use prune::{build_exit_paths, build_exit_paths_with_excludes};
pub use rebind::{RebindResult, parse_workspace_yaml_with_migration, rebind_workspace, reconcile_workspace};
pub use routine_rules::{CompiledRuleIndex, CompiledRuleLayer};
pub use rule_sets::rule_set_provider_name;
pub use scan_types::{BudgetStatusView, ManualScanReport, PathScanEntry, ScanProgress, ScanStage, ThroughputSample};
pub use scoring::{compute_route_score_u32, compute_route_utility};
pub use sub_rule_extract::preview_extracted_rules;
pub use supervisor::GuardSupervisor;
pub use telemetry::{
    AlertSeverity, CompileAlert, ExitIpCheckResult, ExitRuntimeState, ExitTelemetry, FreezeReason, GlobalBypassWarning,
    PathOrigin,
};
