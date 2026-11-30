use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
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
    },
    Group {
        source_id: String,
        group_name: String,
        #[serde(default)]
        exclude: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DirectToExitPolicy {
    #[default]
    Off,
    FallbackOnly,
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
}

impl Default for RelayPoolConfig {
    fn default() -> Self {
        Self {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: Vec::new(),
            tier2_sources: Vec::new(),
            exclude: Vec::new(),
            max_per_entry: 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ManualPathSpec {
    // 0 hops represents an explicit manual direct route (local -> exit), 1 or 2 hops represent relayed routes.
    pub hops: Vec<NodeRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ManualRouteConfig {
    pub primary: Option<ManualPathSpec>,
    pub backups: Vec<ManualPathSpec>,
    pub strict_manual_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ChainExitConfig {
    pub id: String,
    pub display_name: String,
    pub exit_node: NodeRef,
    #[serde(default)]
    pub direct_to_exit: DirectToExitPolicy,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub relay_pool: RelayPoolConfig,
    #[serde(default)]
    pub manual_route: ManualRouteConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    #[default]
    Rule,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServicePackId {
    OpenAi,
    Anthropic,
    GoogleAi,
    Github,
    Telegram,
    CorporateSsh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum ClaimMatch {
    Process(String),
    Domain(String),
    Ip(String),
    ServicePack(ServicePackId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClaimTarget {
    ChainExit { exit_id: String },
    RegularNode { node: NodeRef },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FailPolicy {
    #[default]
    FailClosed,
    FailOpen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Layer1Claim {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub match_rule: ClaimMatch,
    pub target: ClaimTarget,
    #[serde(default)]
    pub fail_policy: FailPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Layer2Engine {
    Builtin {
        cn_direct: bool,
        #[serde(default)]
        custom_direct: Vec<String>,
        #[serde(default)]
        custom_reject: Vec<String>,
    },
    PrimarySubscription {
        primary_source_id: String,
    },
}

impl Default for Layer2Engine {
    fn default() -> Self {
        Self::Builtin {
            cn_direct: true,
            custom_direct: Vec::new(),
            custom_reject: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OutboundTarget {
    ChainExit {
        exit_id: String,
    },
    RegularNode {
        node: NodeRef,
    },
    PrimaryGroup {
        group_name: String,
    },
    #[default]
    Direct,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ClientRoutingConfig {
    pub mode: RoutingMode,
    pub layer1_claims: Vec<Layer1Claim>,
    pub layer2_engine: Layer2Engine,
    pub default_outbound: OutboundTarget,
    pub global_outbound: OutboundTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ProbeSettings {
    pub enabled: bool,
    pub guard_interval_secs: u64,
    pub targets: Vec<String>,
    pub ip_echo_url: String,
    pub throughput_probe_url: String,
    pub probe_duration_ms: u64,
    pub max_download_kb: u32,
    pub per_exit_daily_budget_mb: u32,
    pub global_daily_budget_mb: u32,
    pub max_2hop_rtt_ms: u32,
    pub max_detour_ms: i32,
}

impl Default for ProbeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            guard_interval_secs: 60,
            targets: vec![
                "https://cp.cloudflare.com/generate_204".to_owned(),
                "https://www.gstatic.com/generate_204".to_owned(),
            ],
            ip_echo_url: "https://api.ipify.org".to_owned(),
            throughput_probe_url: "https://speed.cloudflare.com/__down?bytes=1048576".to_owned(),
            probe_duration_ms: 2500,
            max_download_kb: 1024,
            per_exit_daily_budget_mb: 50,
            global_daily_budget_mb: 80,
            max_2hop_rtt_ms: 650,
            max_detour_ms: 150,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ChainWorkspaceConfig {
    pub version: u32,
    pub routing: ClientRoutingConfig,
    pub chain_exits: Vec<ChainExitConfig>,
    pub probe: ProbeSettings,
}

impl Default for ChainWorkspaceConfig {
    fn default() -> Self {
        Self {
            version: 1,
            routing: ClientRoutingConfig::default(),
            chain_exits: Vec::new(),
            probe: ProbeSettings::default(),
        }
    }
}
