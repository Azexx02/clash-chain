use crate::asset::{AssetPool, PhysicalNode};
use crate::compiler::CompiledExitInfo;
use crate::custom_groups::{CompiledGroups, compile_proxy_groups};
use crate::dag::CompiledPath;
use crate::dns::{build_managed_dns, build_managed_sniffer};
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainExitConfig, ChainWorkspaceConfig, Layer2Engine, OutboundTarget, RoutingMode};
use crate::routine_rules::CompiledRuleIndex;
use crate::rule_sets::build_rule_providers;
use crate::rules::{build_mode_2a_rules_with_groups, probe_slot_names};
use crate::telemetry::{AlertSeverity, CompileAlert};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{HashMap, HashSet};

pub(crate) fn build_physical_proxies(pool: &AssetPool) -> Vec<Value> {
    pool.all_nodes()
        .into_iter()
        .map(|node| Value::Mapping(node.mapping_for()))
        .collect()
}

pub(crate) fn emit_path_proxies(path: &CompiledPath, exit_phys: &PhysicalNode, pool: &AssetPool, out: &mut Vec<Value>) {
    match path.hops.as_slice() {
        [] => {
            let mut m = exit_phys.raw_mapping.clone();
            m.insert(Value::from("name"), Value::from(path.obj_name.clone()));
            m.remove("dialer-proxy");
            out.push(Value::Mapping(m));
        }
        [r1] => {
            let Some(r1_phys) = pool.find_node(r1) else { return };
            let mut m = exit_phys.raw_mapping.clone();
            m.insert(Value::from("name"), Value::from(path.obj_name.clone()));
            m.insert(Value::from("dialer-proxy"), Value::from(r1_phys.effective_proxy_name()));
            out.push(Value::Mapping(m));
        }
        hops => {
            let Some(phys_hops): Option<Vec<&PhysicalNode>> = hops.iter().map(|h| pool.find_node(h)).collect() else {
                return;
            };
            if path.helper_obj_names.len() < phys_hops.len() - 1 {
                return;
            }
            let mut prev_proxy = phys_hops[0].effective_proxy_name().to_owned();
            for (idx, hop_phys) in phys_hops.iter().enumerate().skip(1) {
                let helper_name = &path.helper_obj_names[idx - 1];
                let mut hop_map = hop_phys.raw_mapping.clone();
                hop_map.insert(Value::from("name"), Value::from(helper_name.clone()));
                hop_map.insert(Value::from("dialer-proxy"), Value::from(prev_proxy.clone()));
                out.push(Value::Mapping(hop_map));
                prev_proxy.clone_from(helper_name);
            }
            let mut exit_map = exit_phys.raw_mapping.clone();
            exit_map.insert(Value::from("name"), Value::from(path.obj_name.clone()));
            exit_map.insert(Value::from("dialer-proxy"), Value::from(prev_proxy));
            out.push(Value::Mapping(exit_map));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_mode_2a_config(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_ports: &[u16],
    compiled_proxies: Vec<Value>,
    mut proxy_groups: Vec<Value>,
    probe_members: Vec<String>,
    compiled_exits: &HashMap<String, CompiledExitInfo>,
    healthy_exits: &HashSet<String>,
    desired_selections: &mut Vec<(String, String)>,
    alerts: &mut Vec<CompileAlert>,
) -> (Mapping, CompiledRuleIndex) {
    let ports = if probe_ports.is_empty() {
        vec![17899]
    } else {
        probe_ports.to_vec()
    };

    let compiled_groups = compile_proxy_groups(workspace, pool, healthy_exits, &mut proxy_groups);
    let visible = build_visible_outbounds(&workspace.chain_exits, compiled_exits, &compiled_groups, pool);
    let default_target = resolve_outbound_target(
        &workspace.routing.default_outbound,
        healthy_exits,
        &compiled_groups,
        pool,
        alerts,
        "DEFAULT_OUTBOUND_FAIL_CLOSED",
    );
    let global_target = resolve_outbound_target(
        &workspace.routing.global_outbound,
        healthy_exits,
        &compiled_groups,
        pool,
        alerts,
        "GLOBAL_OUTBOUND_FAIL_CLOSED",
    );

    proxy_groups.push(build_default_outbound_group(&visible, &default_target));
    proxy_groups.push(build_global_group(&visible, &global_target));
    for slot in 0..ports.len() {
        let (_, sel_name) = probe_slot_names(slot);
        proxy_groups.push(build_probe_group(&sel_name, probe_members.clone(), pool));
    }
    desired_selections.push((
        format!("{RESERVED_OBJECT_PREFIX}default_outbound"),
        default_target.clone(),
    ));
    desired_selections.push(("GLOBAL".to_owned(), global_target));

    let (rules, rule_index) = build_mode_2a_rules_with_groups(
        workspace,
        pool,
        healthy_exits,
        &default_target,
        &compiled_groups,
        ports.len(),
        alerts,
    );
    let Layer2Engine::Builtin { rule_sets, .. } = &workspace.routing.layer2_engine;
    let rule_providers = build_rule_providers(rule_sets, alerts);
    let mapping = assemble_mihomo_mapping(
        workspace.routing.mode,
        &ports,
        compiled_proxies,
        proxy_groups,
        build_managed_dns(pool),
        build_managed_sniffer(),
        rule_providers,
        rules,
    );
    (mapping, rule_index)
}

fn build_visible_outbounds(
    exits: &[ChainExitConfig],
    compiled_exits: &HashMap<String, CompiledExitInfo>,
    groups: &CompiledGroups,
    pool: &AssetPool,
) -> Vec<String> {
    let mut members = Vec::new();
    for exit in exits {
        if let Some(info) = compiled_exits.get(&exit.id)
            && info.healthy
        {
            members.push(info.selector_group.clone());
        }
    }
    for target_name in groups.custom_group_targets.values() {
        members.push(target_name.clone());
    }
    for node in pool.all_nodes() {
        members.push(node.effective_proxy_name().to_owned());
    }
    members.push("DIRECT".to_owned());
    members
}

fn resolve_outbound_target(
    target: &OutboundTarget,
    healthy_exits: &HashSet<String>,
    groups: &CompiledGroups,
    pool: &AssetPool,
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
                nav_section: Some("home".to_owned()),
                board_id: None,
            });
            "REJECT".to_owned()
        }
        OutboundTarget::CustomGroup { group_id } => {
            if let Some(name) = groups.custom_group_targets.get(group_id) {
                return name.clone();
            }
            alerts.push(CompileAlert {
                code: "CUSTOM_GROUP_EMPTY_FALLBACK".to_owned(),
                severity: AlertSeverity::Warning,
                message: format!("Selected custom group '{group_id}' has no members; fell back to DIRECT"),
                exit_id: None,
                claim_id: None,
                nav_section: Some("subscriptions".to_owned()),
                board_id: None,
            });
            "DIRECT".to_owned()
        }
        OutboundTarget::RegularNode { node } => pool
            .find_node(node)
            .map_or_else(|| "DIRECT".to_owned(), |phys| phys.effective_proxy_name().to_owned()),
        OutboundTarget::Direct => "DIRECT".to_owned(),
    }
}

fn ordered_group_members(visible: &[String], target: &str) -> Vec<String> {
    let mut members = Vec::with_capacity(visible.len() + 1);
    if !target.is_empty() {
        members.push(target.to_owned());
    }
    for item in visible {
        if item != target {
            members.push(item.clone());
        }
    }
    members
}

pub(crate) fn build_default_outbound_group(visible: &[String], target: &str) -> Value {
    let mut members = ordered_group_members(visible, target);
    if target == "REJECT" && !members.iter().any(|m| m == "REJECT") {
        members.push("REJECT".to_owned());
    }
    hidden_select_group(&format!("{RESERVED_OBJECT_PREFIX}default_outbound"), &members)
}

pub(crate) fn build_global_group(visible: &[String], target: &str) -> Value {
    // Explicit GLOBAL override: exclude all hidden _co.*.u*/p*/r2*/direct/probe_sel path objects.
    let mut members = ordered_group_members(visible, target);
    if target == "REJECT" && !members.iter().any(|m| m == "REJECT") {
        members.push("REJECT".to_owned());
    }
    select_group("GLOBAL", &members)
}

pub(crate) fn build_probe_group(group_name: &str, mut probe_members: Vec<String>, pool: &AssetPool) -> Value {
    let mut seen = HashSet::new();
    probe_members.retain(|m| seen.insert(m.clone()));
    if probe_members.is_empty() {
        for node in pool.all_nodes().into_iter().take(8) {
            if seen.insert(node.namespaced_name.clone()) {
                probe_members.push(node.namespaced_name.clone());
            }
        }
    }
    if seen.insert("DIRECT".to_owned()) {
        probe_members.push("DIRECT".to_owned());
    }
    hidden_select_group(group_name, &probe_members)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn assemble_mihomo_mapping(
    mode: RoutingMode,
    probe_ports: &[u16],
    proxies: Vec<Value>,
    proxy_groups: Vec<Value>,
    dns: Mapping,
    sniffer: Mapping,
    rule_providers: Mapping,
    rules: Vec<String>,
) -> Mapping {
    let mut cfg = Mapping::new();
    let mode_str = match mode {
        RoutingMode::Rule => "rule",
        RoutingMode::Global => "global",
    };
    cfg.insert(Value::from("mode"), Value::from(mode_str));
    cfg.insert(Value::from("find-process-mode"), Value::from("always"));
    cfg.insert(Value::from("proxies"), Value::Sequence(proxies));
    cfg.insert(Value::from("proxy-groups"), Value::Sequence(proxy_groups));
    cfg.insert(Value::from("dns"), Value::Mapping(dns));
    cfg.insert(Value::from("sniffer"), Value::Mapping(sniffer));
    if !rule_providers.is_empty() {
        cfg.insert(Value::from("rule-providers"), Value::Mapping(rule_providers));
    }
    let listeners: Vec<Value> = probe_ports
        .iter()
        .enumerate()
        .map(|(slot, &port)| probe_listener_value(slot, port))
        .collect();
    cfg.insert(Value::from("listeners"), Value::Sequence(listeners));
    cfg.insert(
        Value::from("rules"),
        Value::Sequence(rules.into_iter().map(Value::String).collect()),
    );
    cfg
}

pub(crate) fn select_group(name: &str, members: &[String]) -> Value {
    let mut map = Mapping::new();
    map.insert(Value::from("name"), Value::from(name));
    map.insert(Value::from("type"), Value::from("select"));
    map.insert(
        Value::from("proxies"),
        Value::Sequence(members.iter().map(|s| Value::String(s.clone())).collect()),
    );
    Value::Mapping(map)
}

pub(crate) fn hidden_select_group(name: &str, members: &[String]) -> Value {
    let mut val = select_group(name, members);
    if let Some(map) = val.as_mapping_mut() {
        map.insert(Value::from("hidden"), Value::Bool(true));
    }
    val
}

fn probe_listener_value(slot: usize, probe_port: u16) -> Value {
    let (in_name, sel_name) = probe_slot_names(slot);
    let mut listener = Mapping::new();
    listener.insert(Value::from("name"), Value::from(in_name));
    listener.insert(Value::from("type"), Value::from("mixed"));
    listener.insert(Value::from("listen"), Value::from("127.0.0.1"));
    listener.insert(Value::from("port"), Value::from(probe_port));
    // Bind directly to _co.probe_sel* so loopback probes bypass GLOBAL outbound even in mode: global.
    listener.insert(Value::from("proxy"), Value::from(sel_name));
    Value::Mapping(listener)
}

pub(crate) fn empty_unhealthy_exit(exit: &ChainExitConfig, selector_group: String) -> CompiledExitInfo {
    CompiledExitInfo {
        exit_id: exit.id.clone(),
        exit_fingerprint: exit.exit_node.fingerprint.clone(),
        display_name: exit.display_name.clone(),
        selector_group,
        paths: Vec::new(),
        default_path_obj: "REJECT".to_owned(),
        relay_names: Vec::new(),
        relay_probes: Vec::new(),
        relay_proxy_map: HashMap::new(),
        subscription_proxy_map: HashMap::new(),
        paused: exit.paused,
        strict_manual_only: exit.manual_route.strict_manual_only,
        healthy: false,
    }
}
