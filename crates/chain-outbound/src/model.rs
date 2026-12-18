pub use crate::routine_rules_model::{
    ExtractedRuleBucket, ExtractedRulesSummary, ExtractedSubscriptionRule, RoutineRuleTarget, RuleSetBehavior,
    RuleSetConfig, RuleSetFormat, SpecializedGroupRuleSummary, SubGroupRulePolicy, SubscriptionRulePolicy,
    SubscriptionRulesPreview,
};
pub use crate::routing_model::{
    ClaimMatch, ClaimTarget, ClientRoutingConfig, CustomProxyGroup, CustomProxyGroupType, FailPolicy, Layer1Claim,
    Layer2Engine, OutboundTarget, ProbeSettings, RoutingMode, ServicePackId, default_cn_direct_rules,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NodeRef {
    pub source_id: String,
    pub fingerprint: String,
    pub display_name: String,
    pub entry_domain: String,
}
impl NodeRef {
    #[must_use]
    pub const fn identity_key(&self) -> (&str, &str) {
        (self.source_id.as_str(), self.fingerprint.as_str())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RelaySourceItem {
    Node {
        node: NodeRef,
    },
    Subscription {
        source_id: String,
        label: String,
        #[serde(default)]
        exclude: Vec<String>,
        #[serde(default)]
        instance_id: Option<String>,
    },
    Group {
        source_id: String,
        group_name: String,
        #[serde(default)]
        exclude: Vec<String>,
        #[serde(default)]
        instance_id: Option<String>,
    },
    CustomGroup {
        group_id: String,
        label: String,
        #[serde(default)]
        exclude: Vec<String>,
        #[serde(default)]
        instance_id: Option<String>,
    },
    CustomPackage {
        package_id: String,
        label: String,
        #[serde(default)]
        nodes: Vec<NodeRef>,
        #[serde(default)]
        exclude: Vec<String>,
        #[serde(default)]
        instance_id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DirectToExitPolicy {
    Off,
    FallbackOnly,
    #[default]
    Candidate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RelayTierMode {
    #[default]
    Unified,
    Split2Tier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct RelayPoolConfig {
    pub tier_mode: RelayTierMode,
    pub tier1_sources: Vec<RelaySourceItem>,
    pub tier2_sources: Vec<RelaySourceItem>,
    pub exclude: Vec<String>,
    pub max_per_entry: u16,
    #[serde(default = "default_max_hops")]
    pub max_hops: u8,
    #[serde(default = "default_auto_max_hops")]
    pub auto_max_hops: u8,
}

const fn default_max_hops() -> u8 {
    2
}

const fn default_auto_max_hops() -> u8 {
    2
}

impl RelayPoolConfig {
    #[must_use]
    pub fn effective_auto_max_hops(&self) -> u8 {
        self.auto_max_hops.min(self.max_hops).clamp(1, 4)
    }
}

impl Default for RelayPoolConfig {
    fn default() -> Self {
        Self {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: Vec::new(),
            tier2_sources: Vec::new(),
            exclude: Vec::new(),
            max_per_entry: 2,
            max_hops: default_max_hops(),
            auto_max_hops: default_auto_max_hops(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ManualPathMode {
    #[default]
    Exact,
    FixedEntry,
    FixedExit,
    FixedEnds,
    FixedSegment,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ManualPathSpec {
    // 0 hops represents an explicit manual direct route (local -> exit), 1 or 2 hops represent relayed routes.
    pub hops: Vec<NodeRef>,
    #[serde(default)]
    pub mode: ManualPathMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GraphEndpoint {
    Local,
    Node {
        node: NodeRef,
    },
    Subscription {
        source_id: String,
        #[serde(default)]
        instance_id: Option<String>,
    },
    Group {
        source_id: String,
        group_name: String,
        #[serde(default)]
        instance_id: Option<String>,
    },
    CustomGroup {
        group_id: String,
        #[serde(default)]
        instance_id: Option<String>,
    },
    CustomPackage {
        package_id: String,
        #[serde(default)]
        instance_id: Option<String>,
    },
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ManualEdgePriority {
    #[default]
    Backup,
    Priority,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ManualGraphEdge {
    pub id: String,
    pub from: GraphEndpoint,
    pub to: GraphEndpoint,
    #[serde(default)]
    pub source_handle: Option<String>,
    #[serde(default)]
    pub target_handle: Option<String>,
    #[serde(default)]
    pub priority: ManualEdgePriority,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ManualRouteConfig {
    pub primary: Option<ManualPathSpec>,
    pub backups: Vec<ManualPathSpec>,
    #[serde(default)]
    pub edges: Vec<ManualGraphEdge>,
    pub strict_manual_only: bool,
}

fn default_board_id() -> String {
    "default".to_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ChainExitConfig {
    pub id: String,
    pub display_name: String,
    pub exit_node: NodeRef,
    #[serde(default = "default_board_id")]
    pub board_id: String,
    #[serde(default)]
    pub direct_to_exit: DirectToExitPolicy,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub relay_pool: RelayPoolConfig,
    #[serde(default)]
    pub manual_route: ManualRouteConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchBoard {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub relay_pool: RelayPoolConfig,
    #[serde(default)]
    pub shared_edges: Vec<ManualGraphEdge>,
}

#[must_use]
pub fn extract_shared_edges(edges: &[ManualGraphEdge]) -> Vec<ManualGraphEdge> {
    edges.iter().filter(|e| e.to != GraphEndpoint::Exit).cloned().collect()
}

fn touches_exit_node(ep: &GraphEndpoint, exit: &ChainExitConfig) -> bool {
    matches!(ep, GraphEndpoint::Node { node } if node.identity_key() == exit.exit_node.identity_key())
}

impl WorkbenchBoard {
    pub fn sync_to_exit(&self, exit: &mut ChainExitConfig) {
        exit.relay_pool = self.relay_pool.clone();
        let mut merged = Vec::new();
        let mut seen = HashSet::new();

        for edge in &self.shared_edges {
            if edge.to == GraphEndpoint::Exit
                || touches_exit_node(&edge.from, exit)
                || touches_exit_node(&edge.to, exit)
            {
                continue;
            }
            if seen.insert((edge.from.clone(), edge.to.clone())) {
                merged.push(edge.clone());
            }
        }
        for edge in &exit.manual_route.edges {
            if edge.to != GraphEndpoint::Exit || touches_exit_node(&edge.from, exit) {
                continue;
            }
            if seen.insert((edge.from.clone(), edge.to.clone())) {
                merged.push(edge.clone());
            }
        }
        exit.manual_route.edges = merged;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ChainWorkspaceConfig {
    pub version: u32,
    pub routing: ClientRoutingConfig,
    pub chain_exits: Vec<ChainExitConfig>,
    #[serde(default)]
    pub boards: Vec<WorkbenchBoard>,
    pub probe: ProbeSettings,
    #[serde(default)]
    pub excluded_relay_nodes: Vec<String>,
    #[serde(default)]
    pub subscription_excluded_nodes: Vec<String>,
    #[serde(default)]
    pub custom_groups: Vec<CustomProxyGroup>,
}
