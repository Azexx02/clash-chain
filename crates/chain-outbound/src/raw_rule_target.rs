use crate::asset::AssetPool;
use crate::custom_groups::CompiledGroups;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainWorkspaceConfig, ClaimTarget, Layer2Engine, OutboundTarget, RoutineRuleTarget, RoutingMode};
use crate::telemetry::{AlertSeverity, CompileAlert};
use std::collections::{BTreeSet, HashSet};

pub(crate) enum RawRuleTargetRef<'a> {
    Exit(&'a str),
    CustomGroup(&'a str),
    SourceGroup(&'a str, &'a str),
    RegularNode(&'a str, &'a str),
}

pub(crate) fn extract_raw_rule_target(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let mut parts = trimmed.split(',').map(str::trim);
    let _kind = parts.next()?;
    let _pattern = parts.next()?;
    let target = parts.next()?;
    if target.is_empty() || target.eq_ignore_ascii_case("no-resolve") {
        None
    } else {
        Some(target)
    }
}

pub(crate) fn parse_raw_rule_target(token: &str) -> Option<RawRuleTargetRef<'_>> {
    let token = token.trim();
    if let Some(exit_id) = token.strip_prefix("EXIT:").filter(|s| !s.is_empty()) {
        return Some(RawRuleTargetRef::Exit(exit_id));
    }
    if let Some(exit_id) = token
        .strip_prefix(RESERVED_OBJECT_PREFIX)
        .and_then(|s| s.strip_suffix(".sel"))
        .filter(|s| !s.is_empty() && !s.contains('.'))
    {
        return Some(RawRuleTargetRef::Exit(exit_id));
    }
    if let Some(group_id) = token.strip_prefix("CG:").filter(|s| !s.is_empty()) {
        return Some(RawRuleTargetRef::CustomGroup(group_id));
    }
    if let Some(group_id) = token.strip_prefix("_co.cg.").filter(|s| !s.is_empty()) {
        return Some(RawRuleTargetRef::CustomGroup(group_id));
    }
    if let Some((source_id, group_name)) = token.strip_prefix("SG:").and_then(|s| s.split_once('/'))
        && !source_id.is_empty()
        && !group_name.is_empty()
    {
        return Some(RawRuleTargetRef::SourceGroup(source_id, group_name));
    }
    if let Some((source_id, fp)) = token.strip_prefix("NODE:").and_then(|s| s.split_once(':'))
        && !source_id.is_empty()
        && !fp.is_empty()
    {
        return Some(RawRuleTargetRef::RegularNode(source_id, fp));
    }
    None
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
        RoutingMode::Rule => {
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
            collect_cn_direct_active_exits(workspace, &mut active);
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
        RoutingMode::Global => match &workspace.routing.global_outbound {
            OutboundTarget::ChainExit { exit_id } => {
                active.insert(exit_id.clone());
            }
            OutboundTarget::CustomGroup { group_id } => insert_custom_group_exits(workspace, group_id, &mut active),
            OutboundTarget::RegularNode { .. } | OutboundTarget::Direct => {}
        },
    }
    active
}

pub(crate) fn collect_cn_direct_active_exits(workspace: &ChainWorkspaceConfig, active: &mut BTreeSet<String>) {
    let Layer2Engine::Builtin {
        cn_direct,
        cn_direct_rules: Some(lines),
        ..
    } = &workspace.routing.layer2_engine
    else {
        return;
    };
    if !*cn_direct {
        return;
    }
    for line in lines {
        let Some(token) = extract_raw_rule_target(line) else {
            continue;
        };
        match parse_raw_rule_target(token) {
            Some(RawRuleTargetRef::Exit(exit_id)) => {
                active.insert(exit_id.to_owned());
            }
            Some(RawRuleTargetRef::CustomGroup(group_id)) => {
                if let Some(group) = workspace.custom_groups.iter().find(|g| g.id == group_id) {
                    active.extend(group.exit_ids.iter().cloned());
                }
            }
            Some(RawRuleTargetRef::SourceGroup(..) | RawRuleTargetRef::RegularNode(..)) | None => {}
        }
    }
}

pub(crate) fn collect_cn_direct_source_groups(lines: &[String], push_sg: &mut impl FnMut(&str, &str)) {
    for line in lines {
        if let Some(RawRuleTargetRef::SourceGroup(source_id, group_name)) =
            extract_raw_rule_target(line).and_then(parse_raw_rule_target)
        {
            push_sg(source_id, group_name);
        }
    }
}

fn push_missing_target_alert(alerts: &mut Vec<CompileAlert>, detail: String) -> String {
    alerts.push(CompileAlert {
        code: "LAYER2_TARGET_FALLBACK".to_owned(),
        severity: AlertSeverity::Warning,
        message: detail,
        exit_id: None,
        claim_id: None,
        nav_section: Some("routing".to_owned()),
        board_id: None,
    });
    format!("{RESERVED_OBJECT_PREFIX}default_outbound")
}

pub(crate) fn rewrite_raw_rule_target(
    line: String,
    healthy_exits: &HashSet<String>,
    pool: &AssetPool,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
) -> String {
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return line;
    }
    let Some(parsed) = parse_raw_rule_target(parts[2]) else {
        return line;
    };
    let resolved = match parsed {
        RawRuleTargetRef::Exit(exit_id) => {
            if healthy_exits.contains(exit_id) {
                format!("{RESERVED_OBJECT_PREFIX}{exit_id}.sel")
            } else {
                push_missing_target_alert(
                    alerts,
                    format!("Exit '{exit_id}' in builtin rule is unavailable; fell back to default outbound"),
                )
            }
        }
        RawRuleTargetRef::CustomGroup(group_id) => groups
            .custom_group_targets
            .get(group_id)
            .cloned()
            .or_else(|| {
                let candidate = format!("{RESERVED_OBJECT_PREFIX}cg.{group_id}");
                groups.custom_group_targets.values().find(|v| *v == &candidate).cloned()
            })
            .unwrap_or_else(|| {
                push_missing_target_alert(
                    alerts,
                    format!("Custom group '{group_id}' in builtin rule has no members; fell back to default"),
                )
            }),
        RawRuleTargetRef::SourceGroup(source_id, group_name) => groups
            .source_group_targets
            .get(&(source_id.to_owned(), group_name.to_owned()))
            .cloned()
            .unwrap_or_else(|| {
                push_missing_target_alert(
                    alerts,
                    format!("Group '{group_name}' in builtin rule has no members; fell back to default"),
                )
            }),
        RawRuleTargetRef::RegularNode(source_id, fp) => pool.find_by_key(source_id, fp).map_or_else(
            || {
                push_missing_target_alert(
                    alerts,
                    format!("Node '{fp}' in builtin rule is missing; fell back to default outbound"),
                )
            },
            |phys| phys.effective_proxy_name().to_owned(),
        ),
    };

    let mut rebuilt = format!("{},{},{resolved}", parts[0], parts[1]);
    if parts.len() > 3 {
        rebuilt.push(',');
        rebuilt.push_str(&parts[3..].join(","));
    }
    rebuilt
}
