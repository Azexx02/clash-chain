use crate::asset::{SourceGroupCapsule, SubscriptionAsset};
use crate::routine_rules_model::{
    ExtractedRuleBucket, ExtractedRulesSummary, ExtractedSubscriptionRule, SpecializedGroupRuleSummary,
    SubscriptionRulesPreview,
};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;

const ALLOWED_RULE_TYPES: &[&str] = &[
    "DOMAIN",
    "DOMAIN-SUFFIX",
    "DOMAIN-KEYWORD",
    "DOMAIN-REGEX",
    "GEOSITE",
    "IP-CIDR",
    "IP-CIDR6",
    "IP-SUFFIX",
    "IP-ASN",
    "GEOIP",
    "SRC-IP-CIDR",
    "SRC-PORT",
    "DST-PORT",
    "PROCESS-NAME",
    "PROCESS-PATH",
    "NETWORK",
    "UID",
    "DSCP",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinAction {
    Direct,
    Reject,
}

/// Safely extracts whitelisted Clash rules from a read-only subscription mapping into 4 semantic buckets.
pub(crate) fn extract_subscription_rules(
    mapping: &Mapping,
    name_to_fp: &HashMap<String, String>,
    groups: &[SourceGroupCapsule],
) -> (Vec<ExtractedSubscriptionRule>, ExtractedRulesSummary) {
    let Some(raw_rules) = mapping.get("rules").and_then(Value::as_sequence) else {
        return (Vec::new(), ExtractedRulesSummary::default());
    };

    let group_first_member = parse_group_first_members(mapping);
    let valid_groups: HashSet<&str> = groups.iter().map(|g| g.group_name.as_str()).collect();
    let generic_main_group = detect_generic_main_group(raw_rules, &valid_groups);

    let mut extracted = Vec::new();
    let mut summary = ExtractedRulesSummary {
        generic_main_group: generic_main_group.clone(),
        ..ExtractedRulesSummary::default()
    };
    let mut spec_counts: BTreeMap<String, u32> = BTreeMap::new();

    for item in raw_rules {
        let Some(line) = item.as_str().map(str::trim) else {
            summary.skipped_count = summary.skipped_count.saturating_add(1);
            continue;
        };
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((rule_type, payload, raw_target, no_resolve)) = parse_whitelisted_rule(line) else {
            summary.skipped_count = summary.skipped_count.saturating_add(1);
            continue;
        };

        let bucket = resolve_rule_bucket(
            &raw_target,
            &group_first_member,
            name_to_fp,
            &valid_groups,
            generic_main_group.as_deref(),
        );
        let Some(bucket) = bucket else {
            summary.skipped_count = summary.skipped_count.saturating_add(1);
            continue;
        };

        match &bucket {
            ExtractedRuleBucket::Direct => summary.direct_count = summary.direct_count.saturating_add(1),
            ExtractedRuleBucket::Reject => summary.reject_count = summary.reject_count.saturating_add(1),
            ExtractedRuleBucket::SpecializedGroup { group_name } => {
                let entry = spec_counts.entry(group_name.clone()).or_insert(0);
                *entry = entry.saturating_add(1);
            }
            ExtractedRuleBucket::SourceNode { .. } => {
                summary.source_node_count = summary.source_node_count.saturating_add(1);
            }
            ExtractedRuleBucket::GenericMainGroup { .. } => {
                summary.generic_proxy_count = summary.generic_proxy_count.saturating_add(1);
            }
        }

        extracted.push(ExtractedSubscriptionRule {
            rule_type,
            payload,
            no_resolve,
            raw_target,
            bucket,
        });
    }

    summary.specialized_groups = spec_counts
        .into_iter()
        .map(|(group_name, rule_count)| SpecializedGroupRuleSummary { group_name, rule_count })
        .collect();
    (extracted, summary)
}

#[must_use]
pub fn preview_extracted_rules(asset: &SubscriptionAsset, limit: usize) -> SubscriptionRulesPreview {
    let cap = limit.clamp(1, 500);
    let truncated = asset.extracted_rules.len() > cap;
    let items = asset.extracted_rules.iter().take(cap).cloned().collect();
    SubscriptionRulesPreview {
        source_id: asset.source_id.clone(),
        summary: asset.extracted_summary.clone(),
        items,
        truncated,
    }
}

fn parse_group_first_members(mapping: &Mapping) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(groups) = mapping.get("proxy-groups").and_then(Value::as_sequence) else {
        return out;
    };
    for g in groups {
        let Some(g_map) = g.as_mapping() else { continue };
        let Some(name) = g_map.get("name").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        let Some(first) = g_map
            .get("proxies")
            .and_then(Value::as_sequence)
            .and_then(|seq| seq.first())
            .and_then(Value::as_str)
            .map(str::trim)
        else {
            continue;
        };
        if !name.is_empty() && !first.is_empty() {
            out.insert(name.to_owned(), first.to_owned());
        }
    }
    out
}

fn detect_generic_main_group(raw_rules: &[Value], valid_groups: &HashSet<&str>) -> Option<String> {
    for item in raw_rules.iter().rev() {
        let Some(line) = item.as_str().map(str::trim) else {
            continue;
        };
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        if let [kind, target, ..] = parts.as_slice()
            && (kind.eq_ignore_ascii_case("MATCH") || kind.eq_ignore_ascii_case("FINAL"))
            && valid_groups.contains(*target)
        {
            return Some((*target).to_owned());
        }
    }
    None
}

fn resolve_builtin_action(
    target: &str,
    group_first_member: &HashMap<String, String>,
    visited: &mut HashSet<String>,
) -> Option<BuiltinAction> {
    if target.eq_ignore_ascii_case("DIRECT") {
        return Some(BuiltinAction::Direct);
    }
    if target.eq_ignore_ascii_case("REJECT") || target.eq_ignore_ascii_case("REJECT-DROP") {
        return Some(BuiltinAction::Reject);
    }
    if !visited.insert(target.to_owned()) {
        return None;
    }
    let next = group_first_member.get(target)?;
    resolve_builtin_action(next, group_first_member, visited)
}

fn resolve_rule_bucket(
    raw_target: &str,
    group_first_member: &HashMap<String, String>,
    name_to_fp: &HashMap<String, String>,
    valid_groups: &HashSet<&str>,
    generic_main_group: Option<&str>,
) -> Option<ExtractedRuleBucket> {
    let mut visited = HashSet::new();
    match resolve_builtin_action(raw_target, group_first_member, &mut visited) {
        Some(BuiltinAction::Direct) => return Some(ExtractedRuleBucket::Direct),
        Some(BuiltinAction::Reject) => return Some(ExtractedRuleBucket::Reject),
        None => {}
    }
    if let Some(fp) = name_to_fp.get(raw_target) {
        return Some(ExtractedRuleBucket::SourceNode {
            fingerprint: fp.clone(),
            display_name: raw_target.to_owned(),
        });
    }
    if valid_groups.contains(raw_target) {
        if generic_main_group == Some(raw_target) {
            return Some(ExtractedRuleBucket::GenericMainGroup {
                group_name: raw_target.to_owned(),
            });
        }
        return Some(ExtractedRuleBucket::SpecializedGroup {
            group_name: raw_target.to_owned(),
        });
    }
    None
}

fn parse_whitelisted_rule(line: &str) -> Option<(String, String, String, bool)> {
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    let kind_upper = parts[0].to_ascii_uppercase();
    if !ALLOWED_RULE_TYPES.contains(&kind_upper.as_str()) {
        return None;
    }
    let payload = parts[1];
    let target = parts[2];
    if payload.is_empty() || target.is_empty() {
        return None;
    }
    if !validate_payload(&kind_upper, payload) {
        return None;
    }
    let allow_no_resolve = matches!(
        kind_upper.as_str(),
        "IP-CIDR" | "IP-CIDR6" | "IP-SUFFIX" | "IP-ASN" | "GEOIP" | "SRC-IP-CIDR"
    );
    let no_resolve = allow_no_resolve && parts[3..].iter().any(|p| p.eq_ignore_ascii_case("no-resolve"));
    Some((kind_upper, payload.to_owned(), target.to_owned(), no_resolve))
}

fn validate_payload(kind: &str, payload: &str) -> bool {
    match kind {
        "IP-CIDR" | "IP-CIDR6" | "SRC-IP-CIDR" => {
            let Some((ip_part, prefix_part)) = payload.split_once('/') else {
                return false;
            };
            let Ok(ip) = ip_part.parse::<IpAddr>() else {
                return false;
            };
            let Ok(prefix) = prefix_part.parse::<u8>() else {
                return false;
            };
            match ip {
                IpAddr::V4(_) => prefix <= 32,
                IpAddr::V6(_) => prefix <= 128,
            }
        }
        "SRC-PORT" | "DST-PORT" => {
            if let Some((a, b)) = payload.split_once('-') {
                a.parse::<u16>().is_ok() && b.parse::<u16>().is_ok()
            } else {
                payload.parse::<u16>().is_ok()
            }
        }
        _ => !payload.contains(','),
    }
}
