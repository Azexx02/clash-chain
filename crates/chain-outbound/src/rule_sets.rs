use crate::asset::AssetPool;
use crate::custom_groups::CompiledGroups;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::routine_rule_index::{CompiledRuleIndex, CompiledRuleLayer};
use crate::routine_rules::resolve_routine_target;
use crate::routine_rules_model::{RuleSetBehavior, RuleSetConfig, RuleSetFormat};
use crate::telemetry::{AlertSeverity, CompileAlert};
use serde_yaml_ng::{Mapping, Value};
use std::collections::HashSet;

const MIN_RULESET_INTERVAL_SECS: u32 = 300;

fn sanitize_ruleset_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() { "rs".to_owned() } else { cleaned }
}

#[must_use]
pub fn rule_set_provider_name(id: &str) -> String {
    format!("{RESERVED_OBJECT_PREFIX}rs.{}", sanitize_ruleset_id(id))
}

#[must_use]
pub(crate) fn is_valid_ruleset_url(url: &str) -> bool {
    let trimmed = url.trim();
    (trimmed.starts_with("http://") || trimmed.starts_with("https://")) && !trimmed.chars().any(char::is_whitespace)
}

const fn behavior_str(behavior: RuleSetBehavior) -> &'static str {
    match behavior {
        RuleSetBehavior::Domain => "domain",
        RuleSetBehavior::Ipcidr => "ipcidr",
        RuleSetBehavior::Classical => "classical",
    }
}

const fn format_str(format: RuleSetFormat) -> &'static str {
    match format {
        RuleSetFormat::Mrs => "mrs",
        RuleSetFormat::Yaml => "yaml",
        RuleSetFormat::Text => "text",
    }
}

const fn format_ext(format: RuleSetFormat) -> &'static str {
    match format {
        RuleSetFormat::Mrs => "mrs",
        RuleSetFormat::Yaml => "yaml",
        RuleSetFormat::Text => "txt",
    }
}

pub(crate) fn build_rule_providers(rule_sets: &[RuleSetConfig], alerts: &mut Vec<CompileAlert>) -> Mapping {
    let mut providers = Mapping::new();
    let mut seen_names = HashSet::new();

    for rs in rule_sets.iter().filter(|r| r.enabled) {
        if !is_valid_ruleset_url(&rs.url) {
            alerts.push(CompileAlert {
                code: "INVALID_RULESET_URL".to_owned(),
                severity: AlertSeverity::Warning,
                message: format!("Rule set '{}' has invalid URL and was skipped", rs.name),
                exit_id: None,
                claim_id: None,
                nav_section: Some("routing".to_owned()),
                board_id: None,
            });
            continue;
        }
        let provider_name = rule_set_provider_name(&rs.id);
        if !seen_names.insert(provider_name.clone()) {
            continue;
        }
        let safe_id = sanitize_ruleset_id(&rs.id);
        let mut entry = Mapping::new();
        entry.insert(Value::from("type"), Value::from("http"));
        entry.insert(Value::from("behavior"), Value::from(behavior_str(rs.behavior)));
        entry.insert(Value::from("format"), Value::from(format_str(rs.format)));
        entry.insert(Value::from("url"), Value::from(rs.url.trim()));
        entry.insert(
            Value::from("path"),
            Value::from(format!("./rulesets/co_rs_{safe_id}.{}", format_ext(rs.format))),
        );
        entry.insert(
            Value::from("interval"),
            Value::from(rs.interval.max(MIN_RULESET_INTERVAL_SECS)),
        );
        providers.insert(Value::from(provider_name), Value::Mapping(entry));
    }

    providers
}

#[derive(Clone, Copy)]
pub(crate) enum RuleSetPhase {
    Reject,
    Direct,
    Proxy,
}

pub(crate) fn emit_rule_sets_for_phase(
    rule_sets: &[RuleSetConfig],
    pool: &AssetPool,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
    phase: RuleSetPhase,
    rules: &mut Vec<String>,
    index: &mut CompiledRuleIndex,
) {
    let mut seen_names = HashSet::new();
    for rs in rule_sets.iter().filter(|r| r.enabled && is_valid_ruleset_url(&r.url)) {
        let provider_name = rule_set_provider_name(&rs.id);
        if !seen_names.insert(provider_name.clone()) {
            continue;
        }
        let action = resolve_routine_target(&rs.target, pool, groups, alerts, &rs.name);
        let matches_phase = match phase {
            RuleSetPhase::Reject => action == "REJECT",
            RuleSetPhase::Direct => action == "DIRECT",
            RuleSetPhase::Proxy => action != "REJECT" && action != "DIRECT",
        };
        if !matches_phase {
            continue;
        }
        let line = if rs.behavior == RuleSetBehavior::Ipcidr {
            format!("RULE-SET,{provider_name},{action},no-resolve")
        } else {
            format!("RULE-SET,{provider_name},{action}")
        };
        index.record_rule_line(&line, CompiledRuleLayer::Layer2RuleSet);
        rules.push(line);
    }
}
