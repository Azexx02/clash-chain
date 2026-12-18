use crate::asset::{AssetPool, PhysicalNode};
use crate::model::{ChainExitConfig, GraphEndpoint, NodeRef, RelayPoolConfig, RelaySourceItem};
use std::collections::{HashMap, HashSet};

pub(crate) fn expand_sources_filtered<'a>(
    sources: &[RelaySourceItem],
    global_exclude: &[String],
    workspace_excluded: &HashSet<&str>,
    max_per_entry: u16,
    exit_node: &NodeRef,
    pool: &'a AssetPool,
) -> Vec<&'a PhysicalNode> {
    let mut raw_nodes: Vec<&'a PhysicalNode> = Vec::new();
    let mut seen_keys = HashSet::new();

    for source in sources {
        match source {
            RelaySourceItem::Node { node } => {
                if let Some(physical) = pool.find_node(node) {
                    push_physical_candidate(
                        physical,
                        &[],
                        global_exclude,
                        workspace_excluded,
                        exit_node,
                        &mut seen_keys,
                        &mut raw_nodes,
                    );
                }
            }
            RelaySourceItem::Subscription { source_id, exclude, .. } => {
                if let Some(sub) = pool.subscription(source_id) {
                    for physical in &sub.nodes {
                        push_physical_candidate(
                            physical,
                            exclude,
                            global_exclude,
                            workspace_excluded,
                            exit_node,
                            &mut seen_keys,
                            &mut raw_nodes,
                        );
                    }
                }
            }
            RelaySourceItem::Group {
                source_id,
                group_name,
                exclude,
                ..
            } => expand_group_source(
                source_id,
                group_name,
                exclude,
                global_exclude,
                workspace_excluded,
                exit_node,
                pool,
                &mut seen_keys,
                &mut raw_nodes,
            ),
            RelaySourceItem::CustomGroup { group_id, exclude, .. } => expand_node_refs(
                pool.custom_group_members(group_id),
                exclude,
                global_exclude,
                workspace_excluded,
                exit_node,
                pool,
                &mut seen_keys,
                &mut raw_nodes,
            ),
            RelaySourceItem::CustomPackage { nodes, exclude, .. } => expand_node_refs(
                nodes,
                exclude,
                global_exclude,
                workspace_excluded,
                exit_node,
                pool,
                &mut seen_keys,
                &mut raw_nodes,
            ),
        }
    }

    cap_by_entry_domain(raw_nodes, max_per_entry)
}

#[allow(clippy::too_many_arguments)]
fn expand_node_refs<'a>(
    refs: &[NodeRef],
    exclude: &[String],
    global_exclude: &[String],
    workspace_excluded: &HashSet<&str>,
    exit_node: &NodeRef,
    pool: &'a AssetPool,
    seen_keys: &mut HashSet<(&'a str, &'a str)>,
    out: &mut Vec<&'a PhysicalNode>,
) {
    for member in refs {
        if let Some(physical) = pool.find_node(member) {
            push_physical_candidate(
                physical,
                exclude,
                global_exclude,
                workspace_excluded,
                exit_node,
                seen_keys,
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn expand_group_source<'a>(
    source_id: &str,
    group_name: &str,
    exclude: &[String],
    global_exclude: &[String],
    workspace_excluded: &HashSet<&str>,
    exit_node: &NodeRef,
    pool: &'a AssetPool,
    seen_keys: &mut HashSet<(&'a str, &'a str)>,
    out: &mut Vec<&'a PhysicalNode>,
) {
    let Some(sub) = pool.subscription(source_id) else {
        return;
    };
    let Some(group) = sub.groups.iter().find(|g| g.group_name == *group_name) else {
        return;
    };
    for fp in &group.member_fingerprints {
        if let Some(physical) = pool.find_by_key(source_id, fp) {
            push_physical_candidate(
                physical,
                exclude,
                global_exclude,
                workspace_excluded,
                exit_node,
                seen_keys,
                out,
            );
        }
    }
}

fn push_physical_candidate<'a>(
    physical: &'a PhysicalNode,
    item_exclude: &[String],
    global_exclude: &[String],
    workspace_excluded: &HashSet<&str>,
    exit_node: &NodeRef,
    seen_keys: &mut HashSet<(&'a str, &'a str)>,
    out: &mut Vec<&'a PhysicalNode>,
) {
    let key = (physical.source_id.as_str(), physical.fingerprint.as_str());
    if key == exit_node.identity_key() || physical.fingerprint == exit_node.fingerprint {
        return;
    }
    let composite = format!("{}:{}", physical.source_id, physical.fingerprint);
    if workspace_excluded.contains(composite.as_str()) {
        return;
    }
    if is_excluded(physical, item_exclude) || is_excluded(physical, global_exclude) {
        return;
    }
    if seen_keys.insert(key) {
        out.push(physical);
    }
}

fn cap_by_entry_domain<'a>(nodes: Vec<&'a PhysicalNode>, max_per_entry: u16) -> Vec<&'a PhysicalNode> {
    if max_per_entry == 0 {
        return nodes;
    }
    let limit = usize::from(max_per_entry);
    let mut counts: HashMap<&'a str, usize> = HashMap::new();
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let count = counts.entry(node.entry_domain.as_str()).or_insert(0);
        if *count < limit {
            *count += 1;
            out.push(node);
        }
    }
    out
}

pub(crate) fn is_excluded(physical: &PhysicalNode, patterns: &[String]) -> bool {
    let lower = physical.display_name.to_ascii_lowercase();
    patterns.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).any(|pat| {
        if let Some(fp) = pat.strip_prefix("fp:") {
            physical.fingerprint == fp
        } else {
            lower.contains(&pat.to_ascii_lowercase())
        }
    })
}

pub(crate) use crate::pool_slots::{hop_conflicts_with_node, nodes_conflict_for_chain, same_single_package_only};

fn resolve_source_items_matching<'a>(
    rp: &RelayPoolConfig,
    pred: impl Fn(&RelaySourceItem) -> bool,
    fallback: RelaySourceItem,
    workspace_excluded: &HashSet<&str>,
    exit: &ChainExitConfig,
    pool: &'a AssetPool,
) -> Vec<&'a PhysicalNode> {
    let mut matching: Vec<RelaySourceItem> = rp
        .tier1_sources
        .iter()
        .chain(rp.tier2_sources.iter())
        .filter(|s| pred(s))
        .cloned()
        .collect();
    if matching.is_empty() {
        matching.push(fallback);
    }
    expand_sources_filtered(&matching, &rp.exclude, workspace_excluded, 0, &exit.exit_node, pool)
}

pub(crate) fn resolve_endpoint_nodes<'a>(
    ep: &GraphEndpoint,
    exit: &ChainExitConfig,
    pool: &'a AssetPool,
    workspace_excluded: &HashSet<&str>,
) -> Vec<&'a PhysicalNode> {
    let rp = &exit.relay_pool;
    match ep {
        GraphEndpoint::Node { node } => pool
            .find_node(node)
            .filter(|n| {
                (n.source_id.as_str(), n.fingerprint.as_str()) != exit.exit_node.identity_key()
                    && n.fingerprint != exit.exit_node.fingerprint
            })
            .into_iter()
            .collect(),
        GraphEndpoint::Subscription { source_id, instance_id } => resolve_source_items_matching(
            rp,
            |s| {
                matches!(
                    s,
                    RelaySourceItem::Subscription { source_id: sid, instance_id: iid, .. }
                        if sid == source_id && iid == instance_id
                )
            },
            RelaySourceItem::Subscription {
                source_id: source_id.clone(),
                label: String::new(),
                exclude: Vec::new(),
                instance_id: instance_id.clone(),
            },
            workspace_excluded,
            exit,
            pool,
        ),
        GraphEndpoint::Group {
            source_id,
            group_name,
            instance_id,
        } => resolve_source_items_matching(
            rp,
            |s| {
                matches!(
                    s,
                    RelaySourceItem::Group { source_id: sid, group_name: g, instance_id: iid, .. }
                        if sid == source_id && g == group_name && iid == instance_id
                )
            },
            RelaySourceItem::Group {
                source_id: source_id.clone(),
                group_name: group_name.clone(),
                exclude: Vec::new(),
                instance_id: instance_id.clone(),
            },
            workspace_excluded,
            exit,
            pool,
        ),
        GraphEndpoint::CustomGroup { group_id, instance_id } => resolve_source_items_matching(
            rp,
            |s| {
                matches!(
                    s,
                    RelaySourceItem::CustomGroup { group_id: gid, instance_id: iid, .. }
                        if gid == group_id && iid == instance_id
                )
            },
            RelaySourceItem::CustomGroup {
                group_id: group_id.clone(),
                label: String::new(),
                exclude: Vec::new(),
                instance_id: instance_id.clone(),
            },
            workspace_excluded,
            exit,
            pool,
        ),
        GraphEndpoint::CustomPackage {
            package_id,
            instance_id,
        } => resolve_source_items_matching(
            rp,
            |s| {
                matches!(
                    s,
                    RelaySourceItem::CustomPackage { package_id: pid, instance_id: iid, .. }
                        if pid == package_id && iid == instance_id
                )
            },
            RelaySourceItem::CustomPackage {
                package_id: package_id.clone(),
                label: String::new(),
                nodes: Vec::new(),
                exclude: Vec::new(),
                instance_id: instance_id.clone(),
            },
            workspace_excluded,
            exit,
            pool,
        ),
        GraphEndpoint::Local | GraphEndpoint::Exit => Vec::new(),
    }
}
