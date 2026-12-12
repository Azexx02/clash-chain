use crate::model::NodeRef;
use crate::routine_rules_model::{RuleSetConfig, SubscriptionRulePolicy};
use serde::{Deserialize, Serialize};
use specta::Type;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CustomProxyGroupType {
    #[default]
    UrlTest,
    Fallback,
    Select,
    LoadBalance,
}

fn default_group_test_url() -> String {
    "https://cp.cloudflare.com/generate_204".to_owned()
}

const fn default_group_interval() -> u32 {
    300
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CustomProxyGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group_type: CustomProxyGroupType,
    #[serde(default)]
    pub members: Vec<NodeRef>,
    #[serde(default)]
    pub exit_ids: Vec<String>,
    #[serde(default = "default_group_test_url")]
    pub url: String,
    #[serde(default = "default_group_interval")]
    pub interval: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClaimTarget {
    ChainExit { exit_id: String },
    RegularNode { node: NodeRef },
    CustomGroup { group_id: String },
    SourceGroup { source_id: String, group_name: String },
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

#[must_use]
pub fn default_cn_direct_rules() -> Vec<String> {
    [
        "GEOSITE,private,DIRECT",
        "GEOSITE,apple-cn,DIRECT",
        "GEOSITE,microsoft@cn,DIRECT",
        "GEOSITE,steam@cn,DIRECT",
        "GEOSITE,category-games@cn,DIRECT",
        "GEOSITE,cn,DIRECT",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Layer2Engine {
    Builtin {
        cn_direct: bool,
        #[serde(default)]
        cn_direct_rules: Option<Vec<String>>,
        #[serde(default)]
        custom_direct: Vec<String>,
        #[serde(default)]
        custom_reject: Vec<String>,
        #[serde(default)]
        rule_sets: Vec<RuleSetConfig>,
        #[serde(default)]
        subscription_policies: Vec<SubscriptionRulePolicy>,
    },
}

impl Default for Layer2Engine {
    fn default() -> Self {
        Self::Builtin {
            cn_direct: true,
            cn_direct_rules: None,
            custom_direct: Vec::new(),
            custom_reject: Vec::new(),
            rule_sets: Vec::new(),
            subscription_policies: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OutboundTarget {
    ChainExit {
        exit_id: String,
    },
    CustomGroup {
        group_id: String,
    },
    RegularNode {
        node: NodeRef,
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
