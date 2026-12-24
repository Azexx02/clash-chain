use crate::asset::SourceGroupCapsule;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use serde_yaml_ng::{Mapping, Value};
use std::collections::{HashMap, HashSet};

pub(crate) fn parse_group_capsules(
    source_id: &str,
    mapping: &Mapping,
    name_to_fp: &HashMap<String, String>,
) -> Vec<SourceGroupCapsule> {
    let Some(groups) = mapping.get("proxy-groups").and_then(Value::as_sequence) else {
        return Vec::new();
    };
    let mut group_members: HashMap<String, Vec<String>> = HashMap::new();
    let mut order = Vec::new();
    for g in groups {
        let Some(g_map) = g.as_mapping() else { continue };
        let Some(name) = g_map.get("name").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if name.is_empty() || name.starts_with(RESERVED_OBJECT_PREFIX) {
            continue;
        }
        let members: Vec<String> = g_map
            .get("proxies")
            .and_then(Value::as_sequence)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_owned()))
            .collect();
        order.push(name.to_owned());
        group_members.insert(name.to_owned(), members);
    }

    order
        .into_iter()
        .filter_map(|group_name| {
            let (mut visited, mut seen_fps, mut resolved) = (HashSet::new(), HashSet::new(), Vec::new());
            resolve_group_recursive(
                &group_name,
                &group_members,
                name_to_fp,
                &mut visited,
                &mut seen_fps,
                &mut resolved,
            );
            (!resolved.is_empty()).then_some(SourceGroupCapsule {
                source_id: source_id.to_owned(),
                group_name,
                member_fingerprints: resolved,
            })
        })
        .collect()
}

fn resolve_group_recursive(
    group_name: &str,
    group_members: &HashMap<String, Vec<String>>,
    name_to_fp: &HashMap<String, String>,
    visited_groups: &mut HashSet<String>,
    seen_fps: &mut HashSet<String>,
    out: &mut Vec<String>,
) {
    if !visited_groups.insert(group_name.to_owned()) {
        return;
    }
    let Some(members) = group_members.get(group_name) else {
        return;
    };
    for member in members {
        if member.starts_with(RESERVED_OBJECT_PREFIX)
            || matches!(member.as_str(), "DIRECT" | "REJECT" | "PASS" | "REJECT-DROP")
        {
            continue;
        }
        if let Some(fp) = name_to_fp.get(member) {
            if seen_fps.insert(fp.clone()) {
                out.push(fp.clone());
            }
        } else if group_members.contains_key(member) {
            resolve_group_recursive(member, group_members, name_to_fp, visited_groups, seen_fps, out);
        }
    }
}
