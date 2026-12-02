use crate::asset::AssetPool;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainWorkspaceConfig, ClaimTarget, CustomProxyGroup, CustomProxyGroupType};
use serde_yaml_ng::{Mapping, Value};
use sha2::{Digest as _, Sha256};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub(crate) struct CompiledGroups {
    pub custom_group_targets: HashMap<String, String>,
    pub source_group_targets: HashMap<(String, String), String>,
}

pub(crate) fn compile_proxy_groups(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
    proxy_groups: &mut Vec<Value>,
) -> CompiledGroups {
    let mut out = CompiledGroups::default();
    let sub_excluded: HashSet<&str> = workspace
        .subscription_excluded_nodes
        .iter()
        .map(String::as_str)
        .collect();

    for group in &workspace.custom_groups {
        let proxies = resolve_custom_group_members(group, pool, healthy_exits);
        if proxies.is_empty() {
            continue;
        }
        let target_name = format!("{RESERVED_OBJECT_PREFIX}cg.{}", sanitize_id(&group.id));
        proxy_groups.push(build_mihomo_group(
            &target_name,
            group.group_type,
            &proxies,
            &group.url,
            group.interval,
        ));
        out.custom_group_targets.insert(group.id.clone(), target_name);
    }

    let mut needed_source_groups: Vec<(String, String)> = Vec::new();
    let mut seen_sg = HashSet::new();
    for claim in workspace.routing.layer1_claims.iter().filter(|c| c.enabled) {
        if let ClaimTarget::SourceGroup { source_id, group_name } = &claim.target
            && seen_sg.insert((source_id.clone(), group_name.clone()))
        {
            needed_source_groups.push((source_id.clone(), group_name.clone()));
        }
    }

    for (source_id, group_name) in needed_source_groups {
        let proxies = resolve_source_group_members(&source_id, &group_name, pool, &sub_excluded);
        if proxies.is_empty() {
            continue;
        }
        let digest = Sha256::digest(format!("{source_id}:{group_name}").as_bytes());
        let short = hex::encode(&digest[..8]);
        let target_name = format!("{RESERVED_OBJECT_PREFIX}sg.{short}");
        proxy_groups.push(build_mihomo_group(
            &target_name,
            CustomProxyGroupType::UrlTest,
            &proxies,
            "https://cp.cloudflare.com/generate_204",
            300,
        ));
        out.source_group_targets.insert((source_id, group_name), target_name);
    }

    out
}

fn resolve_custom_group_members(
    group: &CustomProxyGroup,
    pool: &AssetPool,
    healthy_exits: &HashSet<String>,
) -> Vec<String> {
    let mut proxies = Vec::new();
    let mut seen = HashSet::new();
    for exit_id in &group.exit_ids {
        if healthy_exits.contains(exit_id) {
            let sel = format!("{RESERVED_OBJECT_PREFIX}{exit_id}.sel");
            if seen.insert(sel.clone()) {
                proxies.push(sel);
            }
        }
    }
    for member in &group.members {
        if let Some(phys) = pool.find_node(member) {
            let name = phys.effective_proxy_name().to_owned();
            if seen.insert(name.clone()) {
                proxies.push(name);
            }
        }
    }
    proxies
}

fn resolve_source_group_members(
    source_id: &str,
    group_name: &str,
    pool: &AssetPool,
    excluded: &HashSet<&str>,
) -> Vec<String> {
    let Some(sub) = pool.subscription(source_id) else {
        return Vec::new();
    };
    let Some(group) = sub.groups.iter().find(|g| g.group_name == group_name) else {
        return Vec::new();
    };
    let mut proxies = Vec::new();
    let mut seen = HashSet::new();
    for fp in &group.member_fingerprints {
        let token = format!("{source_id}:{fp}");
        if excluded.contains(token.as_str()) {
            continue;
        }
        if let Some(phys) = pool.find_by_key(source_id, fp) {
            let name = phys.effective_proxy_name().to_owned();
            if seen.insert(name.clone()) {
                proxies.push(name);
            }
        }
    }
    proxies
}

fn build_mihomo_group(
    name: &str,
    group_type: CustomProxyGroupType,
    members: &[String],
    url: &str,
    interval: u32,
) -> Value {
    let type_str = match group_type {
        CustomProxyGroupType::UrlTest => "url-test",
        CustomProxyGroupType::Fallback => "fallback",
        CustomProxyGroupType::Select => "select",
        CustomProxyGroupType::LoadBalance => "load-balance",
    };
    let mut map = Mapping::new();
    map.insert(Value::from("name"), Value::from(name));
    map.insert(Value::from("type"), Value::from(type_str));
    map.insert(Value::from("hidden"), Value::Bool(true));
    map.insert(
        Value::from("proxies"),
        Value::Sequence(members.iter().map(|s| Value::String(s.clone())).collect()),
    );
    if group_type != CustomProxyGroupType::Select {
        let clean_url = if url.trim().is_empty() {
            "https://cp.cloudflare.com/generate_204"
        } else {
            url.trim()
        };
        map.insert(Value::from("url"), Value::from(clean_url));
        map.insert(Value::from("interval"), Value::from(interval.max(30)));
        if group_type == CustomProxyGroupType::UrlTest {
            map.insert(Value::from("tolerance"), Value::from(50));
        }
    }
    Value::Mapping(map)
}

fn sanitize_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "group".to_owned()
    } else {
        cleaned
    }
}
