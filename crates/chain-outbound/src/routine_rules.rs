use crate::asset::AssetPool;
use crate::custom_groups::CompiledGroups;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainWorkspaceConfig, Layer2Engine, default_cn_direct_rules};
pub use crate::routine_rule_index::{CompiledRuleIndex, CompiledRuleLayer};
use crate::routine_rules_model::{
    ExtractedRuleBucket, ExtractedSubscriptionRule, RoutineRuleTarget, SubscriptionRulePolicy,
};
use crate::rule_sets::{RuleSetPhase, emit_rule_sets_for_phase};
use crate::telemetry::{AlertSeverity, CompileAlert};
use std::collections::{HashMap, HashSet};

fn push_fallback_alert(alerts: &mut Vec<CompileAlert>, msg: String) -> String {
    alerts.push(CompileAlert {
        code: "LAYER2_TARGET_FALLBACK".to_owned(),
        severity: AlertSeverity::Warning,
        message: msg,
        exit_id: None,
        claim_id: None,
        nav_section: Some("routing".to_owned()),
        board_id: None,
    });
    format!("{RESERVED_OBJECT_PREFIX}default_outbound")
}

pub(crate) fn resolve_routine_target(
    target: &RoutineRuleTarget,
    pool: &AssetPool,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
    context_label: &str,
) -> String {
    match target {
        RoutineRuleTarget::Direct => "DIRECT".to_owned(),
        RoutineRuleTarget::Reject => "REJECT".to_owned(),
        RoutineRuleTarget::DefaultOutbound => format!("{RESERVED_OBJECT_PREFIX}default_outbound"),
        RoutineRuleTarget::RegularNode { node } => pool.find_node(node).map_or_else(
            || {
                let src_label = pool.source_label(&node.source_id);
                let m = format!(
                    "Node '{}' (source: {src_label}) for {context_label} is missing; fell back to default outbound",
                    node.display_name
                );
                push_fallback_alert(alerts, m)
            },
            |p| p.effective_proxy_name().to_owned(),
        ),
        RoutineRuleTarget::CustomGroup { group_id } => {
            groups.custom_group_targets.get(group_id).cloned().unwrap_or_else(|| {
                push_fallback_alert(
                    alerts,
                    format!("Custom group '{group_id}' for {context_label} has no members; fell back to default"),
                )
            })
        }
        RoutineRuleTarget::SourceGroup { source_id, group_name } => groups
            .source_group_targets
            .get(&(source_id.clone(), group_name.clone()))
            .cloned()
            .unwrap_or_else(|| {
                push_fallback_alert(
                    alerts,
                    format!("Group '{group_name}' for {context_label} has no members; fell back to default"),
                )
            }),
    }
}

fn format_extracted_rule(rule: &ExtractedSubscriptionRule, action: &str) -> String {
    if rule.no_resolve {
        format!("{},{},{action},no-resolve", rule.rule_type, rule.payload)
    } else {
        format!("{},{},{action}", rule.rule_type, rule.payload)
    }
}

fn chain_exit_reject_barrier(rewritten: &str) -> Option<String> {
    let parts: Vec<&str> = rewritten.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    let is_exit_sel = parts[2]
        .strip_prefix(RESERVED_OBJECT_PREFIX)
        .and_then(|s| s.strip_suffix(".sel"))
        .is_some_and(|id| !id.is_empty() && !id.contains('.'));
    if !is_exit_sel {
        return None;
    }
    let mut out = format!("{},{},REJECT", parts[0], parts[1]);
    if parts.len() > 3 {
        out.push(',');
        out.push_str(&parts[3..].join(","));
    }
    Some(out)
}

fn push_indexed(rules: &mut Vec<String>, index: &mut CompiledRuleIndex, line: String, layer: CompiledRuleLayer) {
    index.record_rule_line(&line, layer);
    rules.push(line);
}

pub(crate) fn append_layer2_routine_rules(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
    groups: &CompiledGroups,
    rules: &mut Vec<String>,
    index: &mut CompiledRuleIndex,
    alerts: &mut Vec<CompileAlert>,
) {
    let normalize_line = crate::rules::normalize_rule_line;
    let Layer2Engine::Builtin {
        cn_direct,
        cn_direct_rules,
        custom_direct,
        custom_reject,
        rule_sets,
        subscription_policies,
    } = &workspace.routing.layer2_engine;

    // Phase 2.1: REJECT (custom_reject -> rule_sets reject -> subscription reject)
    for raw in custom_reject {
        if let Some(line) = normalize_line(raw, "REJECT") {
            push_indexed(rules, index, line, CompiledRuleLayer::Layer2Builtin);
        }
    }
    emit_rule_sets_for_phase(rule_sets, pool, groups, alerts, RuleSetPhase::Reject, rules, index);
    emit_sub_rules_for_phase(
        subscription_policies,
        pool,
        groups,
        alerts,
        SubPhase::Reject,
        rules,
        index,
    );

    // Phase 2.2: DIRECT (custom_direct -> rule_sets direct -> subscription direct)
    for raw in custom_direct {
        if let Some(line) = normalize_line(raw, "DIRECT") {
            push_indexed(rules, index, line, CompiledRuleLayer::Layer2Builtin);
        }
    }
    emit_rule_sets_for_phase(rule_sets, pool, groups, alerts, RuleSetPhase::Direct, rules, index);
    emit_sub_rules_for_phase(
        subscription_policies,
        pool,
        groups,
        alerts,
        SubPhase::Direct,
        rules,
        index,
    );

    // Phase 2.3: PROXY SPLIT (rule_sets proxy -> subscription specialized groups & source nodes -> opt-in generic main)
    emit_rule_sets_for_phase(rule_sets, pool, groups, alerts, RuleSetPhase::Proxy, rules, index);
    emit_sub_rules_for_phase(
        subscription_policies,
        pool,
        groups,
        alerts,
        SubPhase::Proxy,
        rules,
        index,
    );

    // Phase 2.4: Domain-only confirmed CN fallback (with optional user target overrides)
    if *cn_direct {
        match cn_direct_rules {
            Some(custom_cn) => {
                for raw in custom_cn {
                    if let Some(line) = normalize_line(raw, "DIRECT") {
                        let rewritten =
                            crate::raw_rule_target::rewrite_raw_rule_target(line, healthy_exits, pool, groups, alerts);
                        let barrier = chain_exit_reject_barrier(&rewritten);
                        push_indexed(rules, index, rewritten, CompiledRuleLayer::Layer2Builtin);
                        rules.extend(barrier);
                    }
                }
            }
            None => {
                for line in default_cn_direct_rules() {
                    push_indexed(rules, index, line, CompiledRuleLayer::Layer2Builtin);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum SubPhase {
    Reject,
    Direct,
    Proxy,
}

fn emit_sub_rules_for_phase(
    policies: &[SubscriptionRulePolicy],
    pool: &AssetPool,
    groups: &CompiledGroups,
    alerts: &mut Vec<CompileAlert>,
    phase: SubPhase,
    rules: &mut Vec<String>,
    index: &mut CompiledRuleIndex,
) {
    for policy in policies.iter().filter(|p| p.enabled) {
        let Some(sub) = pool.subscription(&policy.source_id) else {
            continue;
        };
        let group_map: HashMap<&str, &RoutineRuleTarget> = policy
            .specialized_groups
            .iter()
            .filter(|g| g.enabled)
            .map(|g| (g.group_name.as_str(), &g.target))
            .collect();

        for rule in &sub.extracted_rules {
            let sub_layer = CompiledRuleLayer::Layer2Subscription;
            match (phase, &rule.bucket) {
                (SubPhase::Reject, ExtractedRuleBucket::Reject) if policy.enable_reject => {
                    push_indexed(rules, index, format_extracted_rule(rule, "REJECT"), sub_layer);
                }
                (SubPhase::Direct, ExtractedRuleBucket::Direct) if policy.enable_direct => {
                    push_indexed(rules, index, format_extracted_rule(rule, "DIRECT"), sub_layer);
                }
                (SubPhase::Proxy, ExtractedRuleBucket::SpecializedGroup { group_name }) => {
                    if let Some(&target) = group_map.get(group_name.as_str()) {
                        let act = resolve_routine_target(target, pool, groups, alerts, group_name);
                        push_indexed(rules, index, format_extracted_rule(rule, &act), sub_layer);
                    }
                }
                (SubPhase::Proxy, ExtractedRuleBucket::SourceNode { fingerprint, .. })
                    if !policy.specialized_groups.is_empty() || policy.generic_main_enabled =>
                {
                    if let Some(phys) = pool.find_by_key(&policy.source_id, fingerprint) {
                        let line = format_extracted_rule(rule, phys.effective_proxy_name());
                        push_indexed(rules, index, line, sub_layer);
                    }
                }
                (SubPhase::Proxy, ExtractedRuleBucket::GenericMainGroup { .. }) if policy.generic_main_enabled => {
                    let act =
                        resolve_routine_target(&policy.generic_main_target, pool, groups, alerts, "generic_main_group");
                    push_indexed(rules, index, format_extracted_rule(rule, &act), sub_layer);
                }
                _ => {}
            }
        }
    }
}
