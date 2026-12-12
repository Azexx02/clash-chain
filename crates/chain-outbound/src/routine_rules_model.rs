use crate::model::NodeRef;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RoutineRuleTarget {
    Direct,
    Reject,
    #[default]
    DefaultOutbound,
    RegularNode {
        node: NodeRef,
    },
    CustomGroup {
        group_id: String,
    },
    SourceGroup {
        source_id: String,
        group_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SubGroupRulePolicy {
    pub group_name: String,
    pub enabled: bool,
    #[serde(default)]
    pub target: RoutineRuleTarget,
}

const fn default_true() -> bool {
    true
}

const fn default_ruleset_interval() -> u32 {
    86_400
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RuleSetBehavior {
    #[default]
    Domain,
    Ipcidr,
    Classical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RuleSetFormat {
    #[default]
    Mrs,
    Yaml,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RuleSetConfig {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub url: String,
    #[serde(default)]
    pub behavior: RuleSetBehavior,
    #[serde(default)]
    pub format: RuleSetFormat,
    #[serde(default)]
    pub target: RoutineRuleTarget,
    #[serde(default = "default_ruleset_interval")]
    pub interval: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionRulePolicy {
    pub source_id: String,
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub enable_direct: bool,
    #[serde(default = "default_true")]
    pub enable_reject: bool,
    #[serde(default)]
    pub specialized_groups: Vec<SubGroupRulePolicy>,
    #[serde(default)]
    pub generic_main_enabled: bool,
    #[serde(default)]
    pub generic_main_target: RoutineRuleTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExtractedRuleBucket {
    Direct,
    Reject,
    SpecializedGroup { group_name: String },
    SourceNode { fingerprint: String, display_name: String },
    GenericMainGroup { group_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedSubscriptionRule {
    pub rule_type: String,
    pub payload: String,
    pub no_resolve: bool,
    pub raw_target: String,
    pub bucket: ExtractedRuleBucket,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SpecializedGroupRuleSummary {
    pub group_name: String,
    pub rule_count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedRulesSummary {
    pub direct_count: u32,
    pub reject_count: u32,
    pub specialized_groups: Vec<SpecializedGroupRuleSummary>,
    pub source_node_count: u32,
    pub generic_main_group: Option<String>,
    pub generic_proxy_count: u32,
    pub skipped_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionRulesPreview {
    pub source_id: String,
    pub summary: ExtractedRulesSummary,
    pub items: Vec<ExtractedSubscriptionRule>,
    pub truncated: bool,
}
