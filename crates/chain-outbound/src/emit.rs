use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::CompiledPath;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::RoutingMode;
use serde_yaml_ng::{Mapping, Value};
use std::collections::HashSet;

pub(crate) fn build_physical_proxies(pool: &AssetPool, primary_source_id: Option<&str>) -> Vec<Value> {
    pool.all_nodes()
        .into_iter()
        .map(|node| Value::Mapping(node.mapping_for(primary_source_id)))
        .collect()
}

pub(crate) fn emit_path_proxies(
    path: &CompiledPath,
    exit_phys: &PhysicalNode,
    pool: &AssetPool,
    primary_source_id: Option<&str>,
    out: &mut Vec<Value>,
) {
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
            m.insert(
                Value::from("dialer-proxy"),
                Value::from(r1_phys.effective_proxy_name(primary_source_id)),
            );
            out.push(Value::Mapping(m));
        }
        [r1, r2, ..] => {
            let (Some(r1_phys), Some(r2_phys), Some(r2_obj)) =
                (pool.find_node(r1), pool.find_node(r2), &path.helper_r2_obj_name)
            else {
                return;
            };
            let mut hop2 = r2_phys.raw_mapping.clone();
            hop2.insert(Value::from("name"), Value::from(r2_obj.clone()));
            hop2.insert(
                Value::from("dialer-proxy"),
                Value::from(r1_phys.effective_proxy_name(primary_source_id)),
            );
            out.push(Value::Mapping(hop2));

            let mut exit_map = exit_phys.raw_mapping.clone();
            exit_map.insert(Value::from("name"), Value::from(path.obj_name.clone()));
            exit_map.insert(Value::from("dialer-proxy"), Value::from(r2_obj.clone()));
            out.push(Value::Mapping(exit_map));
        }
    }
}

pub(crate) fn build_default_outbound_group(visible: &[String], target: &str) -> Value {
    let mut members = visible.to_vec();
    if target == "REJECT" && !members.iter().any(|m| m == "REJECT") {
        members.push("REJECT".to_owned());
    }
    select_group(&format!("{RESERVED_OBJECT_PREFIX}default_outbound"), &members)
}

pub(crate) fn build_global_group(visible: &[String], target: &str) -> Value {
    // Explicit GLOBAL override: exclude all hidden _co.*.u*/p*/r2*/direct/probe_sel path objects.
    let mut members = visible.to_vec();
    if target == "REJECT" && !members.iter().any(|m| m == "REJECT") {
        members.push("REJECT".to_owned());
    }
    select_group("GLOBAL", &members)
}

pub(crate) fn build_probe_group(mut probe_members: Vec<String>, pool: &AssetPool) -> Value {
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
    select_group(&format!("{RESERVED_OBJECT_PREFIX}probe_sel"), &probe_members)
}

pub(crate) fn assemble_mihomo_mapping(
    mode: RoutingMode,
    probe_port: u16,
    proxies: Vec<Value>,
    proxy_groups: Vec<Value>,
    dns: Mapping,
    rules: Vec<String>,
) -> Mapping {
    let mut cfg = Mapping::new();
    let mode_str = match mode {
        RoutingMode::Rule => "rule",
        RoutingMode::Global => "global",
    };
    cfg.insert(Value::from("mode"), Value::from(mode_str));
    cfg.insert(Value::from("proxies"), Value::Sequence(proxies));
    cfg.insert(Value::from("proxy-groups"), Value::Sequence(proxy_groups));
    cfg.insert(Value::from("dns"), Value::Mapping(dns));
    cfg.insert(
        Value::from("listeners"),
        Value::Sequence(vec![probe_listener_value(probe_port)]),
    );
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

fn probe_listener_value(probe_port: u16) -> Value {
    let mut listener = Mapping::new();
    listener.insert(Value::from("name"), Value::from("_co_probe_in"));
    listener.insert(Value::from("type"), Value::from("mixed"));
    listener.insert(Value::from("listen"), Value::from("127.0.0.1"));
    listener.insert(Value::from("port"), Value::from(probe_port));
    Value::Mapping(listener)
}
