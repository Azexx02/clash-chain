use crate::asset::AssetPool;
use crate::custom_groups::CompiledGroups;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{
    ChainWorkspaceConfig, ClaimMatch, ClaimTarget, FailPolicy, Layer1Claim, Layer2Engine, OutboundTarget,
    RoutineRuleTarget, ServicePackId,
};
use crate::routine_rules::{CompiledRuleIndex, CompiledRuleLayer, append_layer2_routine_rules};
use crate::telemetry::{AlertSeverity, CompileAlert};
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

pub use crate::dns::build_managed_dns;

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_mode_2a_rules_with_groups(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
    default_outbound_target: &str,
    groups: &CompiledGroups,
    probe_slot_count: usize,
    alerts: &mut Vec<CompileAlert>,
) -> (Vec<String>, CompiledRuleIndex) {
    let mut index = CompiledRuleIndex::default();
    let mut rules = Vec::new();
    for slot in 0..probe_slot_count.max(1) {
        let (in_name, sel_name) = probe_slot_names(slot);
        rules.push(format!("IN-NAME,{in_name},{sel_name}"));
    }
    for lan in LAN_RULES {
        let line = (*lan).to_owned();
        index.record_rule_line(&line, CompiledRuleLayer::SystemBypass);
        rules.push(line);
    }
    for claim in workspace.routing.layer1_claims.iter().filter(|c| c.enabled) {
        let target = resolve_claim_target(claim, pool, healthy_exits, default_outbound_target, groups, alerts);
        for rule_prefix in expand_claim_match(&claim.match_rule) {
            let line = format!("{rule_prefix},{target}");
            index.record_rule_line(&line, CompiledRuleLayer::Layer1Claim);
            rules.push(line);
        }
    }

    append_layer2_routine_rules(workspace, pool, healthy_exits, groups, &mut rules, &mut index, alerts);

    let match_line = format!("MATCH,{RESERVED_OBJECT_PREFIX}default_outbound");
    index.record_rule_line(&match_line, CompiledRuleLayer::Layer3Default);
    rules.push(match_line);
    (rules, index)
}

pub(crate) fn probe_slot_names(slot: usize) -> (String, String) {
    if slot == 0 {
        ("_co_probe_in".to_owned(), format!("{RESERVED_OBJECT_PREFIX}probe_sel"))
    } else {
        (
            format!("_co_probe_in_{slot}"),
            format!("{RESERVED_OBJECT_PREFIX}probe_sel_{slot}"),
        )
    }
}

fn insert_custom_group_exits(workspace: &ChainWorkspaceConfig, group_id: &str, active: &mut BTreeSet<String>) {
    if let Some(group) = workspace.custom_groups.iter().find(|g| g.id == group_id) {
        active.extend(group.exit_ids.iter().cloned());
    }
}

#[must_use]
pub fn collect_active_exit_ids(workspace: &ChainWorkspaceConfig) -> BTreeSet<String> {
    let mut active = BTreeSet::new();
    match workspace.routing.mode {
        crate::model::RoutingMode::Rule => {
            match &workspace.routing.default_outbound {
                OutboundTarget::ChainExit { exit_id } => {
                    active.insert(exit_id.clone());
                }
                OutboundTarget::CustomGroup { group_id } => insert_custom_group_exits(workspace, group_id, &mut active),
                OutboundTarget::RegularNode { .. } | OutboundTarget::Direct => {}
            }
            for claim in workspace.routing.layer1_claims.iter().filter(|c| c.enabled) {
                match &claim.target {
                    ClaimTarget::ChainExit { exit_id } => {
                        active.insert(exit_id.clone());
                    }
                    ClaimTarget::CustomGroup { group_id } => {
                        insert_custom_group_exits(workspace, group_id, &mut active);
                    }
                    ClaimTarget::RegularNode { .. } | ClaimTarget::SourceGroup { .. } => {}
                }
            }
            let Layer2Engine::Builtin {
                rule_sets,
                subscription_policies,
                ..
            } = &workspace.routing.layer2_engine;
            crate::raw_rule_target::collect_cn_direct_active_exits(workspace, &mut active);
            for rs in rule_sets.iter().filter(|r| r.enabled) {
                if let RoutineRuleTarget::CustomGroup { group_id } = &rs.target {
                    insert_custom_group_exits(workspace, group_id, &mut active);
                }
            }
            for policy in subscription_policies.iter().filter(|p| p.enabled) {
                for sg in policy.specialized_groups.iter().filter(|g| g.enabled) {
                    if let RoutineRuleTarget::CustomGroup { group_id } = &sg.target {
                        insert_custom_group_exits(workspace, group_id, &mut active);
                    }
                }
                if policy.generic_main_enabled
                    && let RoutineRuleTarget::CustomGroup { group_id } = &policy.generic_main_target
                {
                    insert_custom_group_exits(workspace, group_id, &mut active);
                }
            }
        }
        crate::model::RoutingMode::Global => match &workspace.routing.global_outbound {
            OutboundTarget::ChainExit { exit_id } => {
                active.insert(exit_id.clone());
            }
            OutboundTarget::CustomGroup { group_id } => insert_custom_group_exits(workspace, group_id, &mut active),
            OutboundTarget::RegularNode { .. } | OutboundTarget::Direct => {}
        },
    }
    active
}

#[must_use]
pub fn describe_outbound_label(target: &OutboundTarget, exit_names: &HashMap<String, String>) -> String {
    match target {
        OutboundTarget::ChainExit { exit_id } => exit_names
            .get(exit_id)
            .map_or_else(|| format!("🔒 {exit_id}"), |name| format!("🔒 {name}")),
        OutboundTarget::CustomGroup { group_id } => format!("⚙ {group_id}"),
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
        ClaimMatch::Process(p) if p.trim().is_empty() => Vec::new(),
        ClaimMatch::Process(p) => vec![format!("PROCESS-NAME,{}", p.trim())],
        ClaimMatch::Domain(raw) => expand_domain_rule(raw),
        ClaimMatch::Ip(raw) => expand_ip_rule(raw),
        ClaimMatch::ServicePack(pack) => service_pack_rules(*pack),
    }
}

fn expand_domain_rule(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Vec::new()
    } else if trimmed.contains(',') {
        vec![trimmed.to_owned()]
    } else {
        vec![format!("DOMAIN-SUFFIX,{trimmed}")]
    }
}

fn format_cidr(raw: &str) -> String {
    if raw.contains('/') {
        raw.to_owned()
    } else if raw.contains(':') {
        format!("{raw}/128")
    } else {
        format!("{raw}/32")
    }
}

fn expand_ip_rule(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.contains(',') {
        return vec![trimmed.to_owned()];
    }
    let cidr = format_cidr(trimmed);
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

pub(crate) fn normalize_rule_line(raw: &str, action: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(',').map(str::trim).collect();
    match parts.as_slice() {
        [single] if !single.is_empty() => {
            if single.parse::<IpAddr>().is_ok() || single.contains('/') {
                let cidr = format_cidr(single);
                let rule_type = if cidr.contains(':') { "IP-CIDR6" } else { "IP-CIDR" };
                Some(format!("{rule_type},{cidr},{action},no-resolve"))
            } else {
                Some(format!("DOMAIN-SUFFIX,{single},{action}"))
            }
        }
        [kind, pattern] => Some(format!("{kind},{pattern},{action}")),
        [kind, pattern, third] if *third == "no-resolve" => Some(format!("{kind},{pattern},{action},no-resolve")),
        [kind, pattern, target] if target.eq_ignore_ascii_case("DEFAULT") => {
            Some(format!("{kind},{pattern},{RESERVED_OBJECT_PREFIX}default_outbound"))
        }
        [kind, pattern, target, rest @ ..] if target.eq_ignore_ascii_case("DEFAULT") => Some(format!(
            "{kind},{pattern},{RESERVED_OBJECT_PREFIX}default_outbound,{}",
            rest.join(",")
        )),
        _ => Some(trimmed.to_owned()),
    }
}
