use crate::asset::{AssetPool, SubscriptionAsset};
use crate::compiler::CompiledExitInfo;
use crate::emit::{assemble_mihomo_mapping, build_default_outbound_group, build_global_group, build_probe_group};
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainExitConfig, ChainWorkspaceConfig, OutboundTarget};
use crate::rules::{build_managed_dns, build_mode_2a_rules, build_rule_preamble};
use crate::telemetry::{AlertSeverity, CompileAlert};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{HashMap, HashSet};

struct PrimaryOverlayMeta {
    primary_group_names: HashSet<String>,
    primary_select_groups: Vec<String>,
    proxy_providers: Option<Mapping>,
    rule_providers: Option<Mapping>,
}

fn apply_primary_overlay(
    sub: &SubscriptionAsset,
    exits: &[ChainExitConfig],
    compiled_exits: &HashMap<String, CompiledExitInfo>,
    visible: &mut Vec<String>,
    proxy_groups: &mut Vec<Value>,
) -> PrimaryOverlayMeta {
    let healthy_selectors = collect_healthy_selectors(exits, compiled_exits);
    let (groups, select_names, all_names) = transform_primary_groups(&sub.raw_proxy_groups, &healthy_selectors);
    let primary_group_names = all_names.iter().cloned().collect();
    merge_unique(visible, &all_names);
    if let Some(target) = find_primary_match_target(&sub.raw_rules)
        && target != "REJECT"
        && !target.starts_with(RESERVED_OBJECT_PREFIX)
    {
        merge_unique(visible, std::slice::from_ref(&target));
    }
    proxy_groups.extend(groups);
    PrimaryOverlayMeta {
        primary_group_names,
        primary_select_groups: select_names,
        proxy_providers: sanitize_providers(sub.raw_proxy_providers.as_ref()),
        rule_providers: sanitize_providers(sub.raw_rule_providers.as_ref()),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_config_output(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_port: u16,
    primary_sub: Option<&SubscriptionAsset>,
    compiled_proxies: Vec<Value>,
    mut proxy_groups: Vec<Value>,
    probe_members: Vec<String>,
    compiled_exits: &HashMap<String, CompiledExitInfo>,
    healthy_exits: &HashSet<String>,
    desired_selections: &mut Vec<(String, String)>,
    alerts: &mut Vec<CompileAlert>,
) -> (Mapping, Vec<String>) {
    let primary_id = primary_sub.map(|sub| sub.source_id.as_str());
    let mut visible = build_visible_outbounds(&workspace.chain_exits, compiled_exits, pool, primary_id);
    let meta = primary_sub.map_or_else(
        || PrimaryOverlayMeta {
            primary_group_names: HashSet::new(),
            primary_select_groups: Vec::new(),
            proxy_providers: None,
            rule_providers: None,
        },
        |sub| {
            apply_primary_overlay(
                sub,
                &workspace.chain_exits,
                compiled_exits,
                &mut visible,
                &mut proxy_groups,
            )
        },
    );

    let default_target = resolve_outbound_target(
        &workspace.routing.default_outbound,
        healthy_exits,
        &meta.primary_group_names,
        pool,
        primary_id,
        alerts,
        "DEFAULT_OUTBOUND_FAIL_CLOSED",
    );
    let global_target = resolve_outbound_target(
        &workspace.routing.global_outbound,
        healthy_exits,
        &meta.primary_group_names,
        pool,
        primary_id,
        alerts,
        "GLOBAL_OUTBOUND_FAIL_CLOSED",
    );

    proxy_groups.push(build_default_outbound_group(&visible, &default_target));
    proxy_groups.push(build_global_group(&visible, &global_target));
    proxy_groups.push(build_probe_group(probe_members, pool));
    desired_selections.push((
        format!("{RESERVED_OBJECT_PREFIX}default_outbound"),
        default_target.clone(),
    ));
    desired_selections.push(("GLOBAL".to_owned(), global_target));

    let rules = match primary_sub {
        Some(sub) => build_mode_2b_rules(workspace, pool, sub, healthy_exits, &default_target, alerts),
        None => build_mode_2a_rules(workspace, pool, healthy_exits, &default_target, alerts),
    };
    let mut cfg = assemble_mihomo_mapping(
        workspace.routing.mode,
        probe_port,
        compiled_proxies,
        proxy_groups,
        build_managed_dns(pool),
        rules,
    );
    if let Some(pp) = meta.proxy_providers {
        cfg.insert(Value::from("proxy-providers"), Value::Mapping(pp));
    }
    if let Some(rp) = meta.rule_providers {
        cfg.insert(Value::from("rule-providers"), Value::Mapping(rp));
    }
    (cfg, meta.primary_select_groups)
}

fn collect_healthy_selectors(
    exits: &[ChainExitConfig],
    compiled_exits: &HashMap<String, CompiledExitInfo>,
) -> Vec<String> {
    exits
        .iter()
        .filter_map(|e| {
            compiled_exits
                .get(&e.id)
                .filter(|info| info.healthy)
                .map(|info| info.selector_group.clone())
        })
        .collect()
}

fn build_mode_2b_rules(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    primary_sub: &SubscriptionAsset,
    healthy_exits: &HashSet<String>,
    default_target: &str,
    alerts: &mut Vec<CompileAlert>,
) -> Vec<String> {
    let mut rules = build_rule_preamble(
        workspace,
        pool,
        healthy_exits,
        default_target,
        Some(primary_sub.source_id.as_str()),
        alerts,
    );
    append_primary_rules(&primary_sub.raw_rules, &mut rules);
    rules.push(format!("MATCH,{RESERVED_OBJECT_PREFIX}default_outbound"));
    rules
}

fn transform_primary_groups(
    raw_groups: &[Value],
    healthy_exit_selectors: &[String],
) -> (Vec<Value>, Vec<String>, Vec<String>) {
    let mut transformed = Vec::new();
    let mut select_names = Vec::new();
    let mut all_names = Vec::new();

    for entry in raw_groups {
        let Some(orig_map) = entry.as_mapping() else {
            continue;
        };
        let Some(name) = orig_map.get("name").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if name.is_empty() || name == "GLOBAL" || name.starts_with(RESERVED_OBJECT_PREFIX) {
            continue;
        }
        all_names.push(name.to_owned());

        let mut group = orig_map.clone();
        inject_include_all_exclusion(&mut group);

        if orig_map.get("type").and_then(Value::as_str) == Some("select") {
            inject_fixed_exits_into_select(&mut group, healthy_exit_selectors);
            select_names.push(name.to_owned());
        }
        transformed.push(Value::Mapping(group));
    }

    (transformed, select_names, all_names)
}

fn inject_include_all_exclusion(group: &mut Mapping) {
    let uses_include_all = ["include-all", "include-all-proxies", "include-all-providers"]
        .into_iter()
        .any(|key| group.get(key).and_then(Value::as_bool) == Some(true));
    if !uses_include_all {
        return;
    }
    let existing = group
        .get("exclude-filter")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let next_filter = existing.map_or_else(|| "^_co\\.".to_owned(), |prev| format!("(?:{prev})|^_co\\."));
    group.insert(Value::from("exclude-filter"), Value::from(next_filter));
}

fn inject_fixed_exits_into_select(group: &mut Mapping, healthy_exit_selectors: &[String]) {
    let mut merged = Vec::new();
    let mut seen = HashSet::new();
    for sel in healthy_exit_selectors {
        if seen.insert(sel.clone()) {
            merged.push(Value::from(sel.clone()));
        }
    }
    if let Some(existing) = group.get("proxies").and_then(Value::as_sequence) {
        for item in existing {
            if let Some(s) = item.as_str() {
                if seen.insert(s.to_owned()) {
                    merged.push(Value::from(s));
                }
            } else {
                merged.push(item.clone());
            }
        }
    }
    group.insert(Value::from("proxies"), Value::Sequence(merged));
}

fn find_primary_match_target(raw_rules: &[String]) -> Option<String> {
    for raw in raw_rules {
        let trimmed = raw.trim();
        let upper = trimmed.to_ascii_uppercase();
        if (upper.starts_with("MATCH,") || upper.starts_with("FINAL,"))
            && let Some((_, target)) = trimmed.split_once(',')
        {
            let target = target.trim();
            if !target.is_empty() {
                return Some(target.to_owned());
            }
        }
    }
    None
}

fn append_primary_rules(raw_rules: &[String], out: &mut Vec<String>) {
    for raw in raw_rules {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("MATCH,") || upper.starts_with("FINAL,") {
            continue;
        }
        out.push(trimmed.to_owned());
    }
}

fn sanitize_providers(maybe_map: Option<&Mapping>) -> Option<Mapping> {
    let src = maybe_map?;
    let mut cleaned = Mapping::new();
    for (k, v) in src {
        if let Some(name) = k.as_str()
            && !name.starts_with(RESERVED_OBJECT_PREFIX)
        {
            cleaned.insert(k.clone(), v.clone());
        }
    }
    (!cleaned.is_empty()).then_some(cleaned)
}

fn build_visible_outbounds(
    exits: &[ChainExitConfig],
    compiled_exits: &HashMap<String, CompiledExitInfo>,
    pool: &AssetPool,
    primary_source_id: Option<&str>,
) -> Vec<String> {
    let mut members = Vec::new();
    for exit in exits {
        if let Some(info) = compiled_exits.get(&exit.id)
            && info.healthy
        {
            members.push(info.selector_group.clone());
        }
    }
    for node in pool.all_nodes() {
        members.push(node.effective_proxy_name(primary_source_id));
    }
    members.push("DIRECT".to_owned());
    members
}

fn merge_unique(target: &mut Vec<String>, extras: &[String]) {
    let mut seen: HashSet<String> = target.iter().cloned().collect();
    for item in extras {
        if seen.insert(item.clone()) {
            target.push(item.clone());
        }
    }
}

fn resolve_outbound_target(
    target: &OutboundTarget,
    healthy_exits: &HashSet<String>,
    primary_group_names: &HashSet<String>,
    pool: &AssetPool,
    primary_source_id: Option<&str>,
    alerts: &mut Vec<CompileAlert>,
    code: &str,
) -> String {
    match target {
        OutboundTarget::ChainExit { exit_id } => {
            if healthy_exits.contains(exit_id) {
                return format!("{RESERVED_OBJECT_PREFIX}{exit_id}.sel");
            }
            alerts.push(CompileAlert {
                code: code.to_owned(),
                severity: AlertSeverity::Error,
                message: format!("Selected fixed exit '{exit_id}' is unavailable; sealed to REJECT"),
                exit_id: Some(exit_id.clone()),
                claim_id: None,
            });
            "REJECT".to_owned()
        }
        OutboundTarget::RegularNode { node } => pool.find_node(node).map_or_else(
            || "DIRECT".to_owned(),
            |phys| phys.effective_proxy_name(primary_source_id),
        ),
        OutboundTarget::PrimaryGroup { group_name } => {
            if primary_group_names.contains(group_name) {
                return group_name.clone();
            }
            alerts.push(CompileAlert {
                code: "PRIMARY_GROUP_MISSING".to_owned(),
                severity: AlertSeverity::Warning,
                message: format!("Primary subscription group '{group_name}' not found; fell back to DIRECT"),
                exit_id: None,
                claim_id: None,
            });
            "DIRECT".to_owned()
        }
        OutboundTarget::Direct => "DIRECT".to_owned(),
    }
}
