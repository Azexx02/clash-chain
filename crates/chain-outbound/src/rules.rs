use crate::asset::AssetPool;
use crate::custom_groups::CompiledGroups;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{
    ChainWorkspaceConfig, ClaimMatch, ClaimTarget, FailPolicy, Layer1Claim, Layer2Engine, OutboundTarget,
    ServicePackId, default_cn_direct_rules,
};
use crate::telemetry::{AlertSeverity, CompileAlert};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::IpAddr;

pub(crate) const LAN_RULES: &[&str] = &[
    "IP-CIDR,127.0.0.0/8,DIRECT,no-resolve",
    "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve",
    "IP-CIDR,172.16.0.0/12,DIRECT,no-resolve",
    "IP-CIDR,192.168.0.0/16,DIRECT,no-resolve",
    "IP-CIDR,169.254.0.0/16,DIRECT,no-resolve",
    "IP-CIDR6,::1/128,DIRECT,no-resolve",
    "IP-CIDR6,fc00::/7,DIRECT,no-resolve",
    "IP-CIDR6,fe80::/10,DIRECT,no-resolve",
];

#[must_use]
pub fn build_managed_dns(_pool: &AssetPool) -> Mapping {
    let mut dns = Mapping::new();
    dns.insert(Value::from("enable"), Value::from(true));
    dns.insert(Value::from("ipv6"), Value::from(false));
    dns.insert(Value::from("enhanced-mode"), Value::from("redir-host"));
    dns.insert(Value::from("respect-rules"), Value::from(true));
    dns.insert(
        Value::from("default-nameserver"),
        seq_str(&["223.5.5.5", "119.29.29.29"]),
    );
    dns.insert(
        Value::from("nameserver"),
        seq_str(&["https://dns.alidns.com/dns-query", "https://doh.pub/dns-query"]),
    );
    dns.insert(
        Value::from("direct-nameserver"),
        seq_str(&["223.5.5.5", "119.29.29.29"]),
    );
    // mihomo requires non-empty proxy-server-nameserver whenever respect-rules is true.
    dns.insert(
        Value::from("proxy-server-nameserver"),
        seq_str(&["223.5.5.5", "119.29.29.29"]),
    );
    dns
}

pub(crate) fn build_mode_2a_rules_with_groups(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
    default_outbound_target: &str,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
) -> Vec<String> {
    let mut rules = build_rule_preamble(workspace, pool, healthy_exits, default_outbound_target, groups, alerts);

    let Layer2Engine::Builtin {
        cn_direct,
        cn_direct_rules,
        custom_direct,
        custom_reject,
    } = &workspace.routing.layer2_engine;
    for raw in custom_reject {
        if let Some(rule) = normalize_rule_line(raw, "REJECT") {
            rules.push(rule);
        }
    }
    for raw in custom_direct {
        if let Some(rule) = normalize_rule_line(raw, "DIRECT") {
            rules.push(rule);
        }
    }
    if *cn_direct {
        match cn_direct_rules {
            Some(custom_cn) => {
                for raw in custom_cn {
                    if let Some(rule) = normalize_rule_line(raw, "DIRECT") {
                        rules.push(rule);
                    }
                }
            }
            None => rules.extend(default_cn_direct_rules()),
        }
    }

    rules.push(format!("MATCH,{RESERVED_OBJECT_PREFIX}default_outbound"));
    rules
}

fn build_rule_preamble(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
    default_outbound_target: &str,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
) -> Vec<String> {
    let mut rules = Vec::new();
    rules.push(format!("IN-NAME,_co_probe_in,{RESERVED_OBJECT_PREFIX}probe_sel"));
    for lan in LAN_RULES {
        rules.push((*lan).to_owned());
    }

    for claim in workspace.routing.layer1_claims.iter().filter(|c| c.enabled) {
        let target = resolve_claim_target(claim, pool, healthy_exits, default_outbound_target, groups, alerts);
        for rule_prefix in expand_claim_match(&claim.match_rule) {
            rules.push(format!("{rule_prefix},{target}"));
        }
    }
    rules
}

#[must_use]
pub fn collect_active_exit_ids(workspace: &ChainWorkspaceConfig) -> BTreeSet<String> {
    let mut active = BTreeSet::new();
    match workspace.routing.mode {
        crate::model::RoutingMode::Rule => {
            if let OutboundTarget::ChainExit { exit_id } = &workspace.routing.default_outbound {
                active.insert(exit_id.clone());
            }
            for claim in workspace.routing.layer1_claims.iter().filter(|c| c.enabled) {
                match &claim.target {
                    ClaimTarget::ChainExit { exit_id } => {
                        active.insert(exit_id.clone());
                    }
                    ClaimTarget::CustomGroup { group_id } => {
                        if let Some(group) = workspace.custom_groups.iter().find(|g| g.id == *group_id) {
                            active.extend(group.exit_ids.iter().cloned());
                        }
                    }
                    ClaimTarget::RegularNode { .. } | ClaimTarget::SourceGroup { .. } => {}
                }
            }
        }
        crate::model::RoutingMode::Global => {
            if let OutboundTarget::ChainExit { exit_id } = &workspace.routing.global_outbound {
                active.insert(exit_id.clone());
            }
        }
    }
    active
}

#[must_use]
pub fn describe_outbound_label(target: &OutboundTarget, exit_names: &HashMap<String, String>) -> String {
    match target {
        OutboundTarget::ChainExit { exit_id } => exit_names
            .get(exit_id)
            .map_or_else(|| format!("🔒 {exit_id}"), |name| format!("🔒 {name}")),
        OutboundTarget::RegularNode { node } => node.display_name.clone(),
        OutboundTarget::Direct => "DIRECT".to_owned(),
    }
}

fn resolve_claim_target(
    claim: &Layer1Claim,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
    default_outbound_target: &str,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
) -> String {
    match &claim.target {
        ClaimTarget::ChainExit { exit_id } => {
            if healthy_exits.contains(exit_id) {
                return format!("{RESERVED_OBJECT_PREFIX}{exit_id}.sel");
            }
            let reason = format!(
                "Fixed exit '{exit_id}' referenced by claim '{}' is unavailable",
                claim.name
            );
            apply_claim_fail_policy(claim, reason, Some(exit_id.clone()), default_outbound_target, alerts)
        }
        ClaimTarget::RegularNode { node } => {
            if let Some(physical) = pool.find_node(node) {
                return physical.effective_proxy_name().to_owned();
            }
            let reason = format!(
                "Node '{}' referenced by claim '{}' is missing",
                node.display_name, claim.name
            );
            apply_claim_fail_policy(claim, reason, None, default_outbound_target, alerts)
        }
        ClaimTarget::CustomGroup { group_id } => {
            if let Some(name) = groups.custom_group_targets.get(group_id) {
                return name.clone();
            }
            let reason = format!("Custom group '{group_id}' for claim '{}' has no members", claim.name);
            apply_claim_fail_policy(claim, reason, None, default_outbound_target, alerts)
        }
        ClaimTarget::SourceGroup { source_id, group_name } => {
            if let Some(name) = groups
                .source_group_targets
                .get(&(source_id.clone(), group_name.clone()))
            {
                return name.clone();
            }
            let reason = format!("Group '{group_name}' for claim '{}' has no members", claim.name);
            apply_claim_fail_policy(claim, reason, None, default_outbound_target, alerts)
        }
    }
}

fn apply_claim_fail_policy(
    claim: &Layer1Claim,
    reason: String,
    exit_id: Option<String>,
    default_outbound_target: &str,
    alerts: &mut Vec<CompileAlert>,
) -> String {
    match claim.fail_policy {
        // Security invariant: fixed-exit claims fail closed to REJECT to guarantee zero IP leakage.
        FailPolicy::FailClosed => {
            alerts.push(CompileAlert {
                code: "LAYER1_CLAIM_FAIL_CLOSED".to_owned(),
                severity: AlertSeverity::Error,
                message: format!("{reason}; compiled to REJECT (fail-closed)"),
                exit_id,
                claim_id: Some(claim.id.clone()),
            });
            "REJECT".to_owned()
        }
        FailPolicy::FailOpen => {
            alerts.push(CompileAlert {
                code: "LAYER1_CLAIM_FAIL_OPEN".to_owned(),
                severity: AlertSeverity::Warning,
                message: format!("{reason}; fell back to default outbound"),
                exit_id,
                claim_id: Some(claim.id.clone()),
            });
            if default_outbound_target == "REJECT" {
                "REJECT".to_owned()
            } else {
                format!("{RESERVED_OBJECT_PREFIX}default_outbound")
            }
        }
    }
}

fn expand_claim_match(rule: &ClaimMatch) -> Vec<String> {
    match rule {
        ClaimMatch::Process(proc_name) => {
            let trimmed = proc_name.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![format!("PROCESS-NAME,{trimmed}")]
            }
        }
        ClaimMatch::Domain(raw) => expand_domain_rule(raw),
        ClaimMatch::Ip(raw) => expand_ip_rule(raw),
        ClaimMatch::ServicePack(pack) => service_pack_rules(*pack),
    }
}

fn expand_domain_rule(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.contains(',') {
        return vec![trimmed.to_owned()];
    }
    vec![format!("DOMAIN-SUFFIX,{trimmed}")]
}

fn expand_ip_rule(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.contains(',') {
        return vec![trimmed.to_owned()];
    }
    let cidr = if trimmed.contains('/') {
        trimmed.to_owned()
    } else if trimmed.contains(':') {
        format!("{trimmed}/128")
    } else {
        format!("{trimmed}/32")
    };
    let prefix = if cidr.contains(':') { "IP-CIDR6" } else { "IP-CIDR" };
    vec![format!("{prefix},{cidr},no-resolve")]
}

fn service_pack_rules(pack: ServicePackId) -> Vec<String> {
    let list: &[&str] = match pack {
        ServicePackId::OpenAi => &[
            "DOMAIN-SUFFIX,openai.com",
            "DOMAIN-SUFFIX,chatgpt.com",
            "DOMAIN-SUFFIX,oaistatic.com",
            "DOMAIN-SUFFIX,oaiusercontent.com",
        ],
        ServicePackId::Anthropic => &["DOMAIN-SUFFIX,anthropic.com", "DOMAIN-SUFFIX,claude.ai"],
        ServicePackId::GoogleAi => &[
            "DOMAIN-SUFFIX,gemini.google.com",
            "DOMAIN-SUFFIX,generativelanguage.googleapis.com",
            "DOMAIN-SUFFIX,aistudio.google.com",
        ],
        ServicePackId::Github => &[
            "DOMAIN-SUFFIX,github.com",
            "DOMAIN-SUFFIX,githubusercontent.com",
            "DOMAIN-SUFFIX,githubassets.com",
        ],
        ServicePackId::Telegram => &[
            "DOMAIN-SUFFIX,t.me",
            "DOMAIN-SUFFIX,telegram.org",
            "IP-CIDR,91.108.4.0/22,no-resolve",
            "IP-CIDR,149.154.160.0/20,no-resolve",
        ],
        ServicePackId::CorporateSsh => &["DST-PORT,22"],
    };
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn normalize_rule_line(raw: &str, action: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(',').map(str::trim).collect();
    match parts.as_slice() {
        [single] if !single.is_empty() => {
            if single.parse::<IpAddr>().is_ok() || single.contains('/') {
                let cidr = if single.contains('/') {
                    (*single).to_owned()
                } else if single.contains(':') {
                    format!("{single}/128")
                } else {
                    format!("{single}/32")
                };
                let rule_type = if cidr.contains(':') { "IP-CIDR6" } else { "IP-CIDR" };
                Some(format!("{rule_type},{cidr},{action},no-resolve"))
            } else {
                Some(format!("DOMAIN-SUFFIX,{single},{action}"))
            }
        }
        [kind, pattern] => Some(format!("{kind},{pattern},{action}")),
        [kind, pattern, third] if *third == "no-resolve" => Some(format!("{kind},{pattern},{action},no-resolve")),
        _ => Some(trimmed.to_owned()),
    }
}

fn seq_str(items: &[&str]) -> Value {
    Value::Sequence(items.iter().map(|s| Value::from(*s)).collect())
}
