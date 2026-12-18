use crate::asset::AssetPool;
use crate::cluster::CompilePathHints;
use crate::dag::{CompiledPath, validate_exit_dag_with_pool};
use crate::emit::{build_physical_proxies, emit_path_proxies, finalize_mode_2a_config, hidden_select_group};
use crate::error::ChainError;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainExitConfig, ChainWorkspaceConfig, ClaimTarget, FailPolicy, OutboundTarget, RoutingMode};
use crate::prune::build_exit_paths_with_hints;
use crate::routine_rules::CompiledRuleIndex;
use crate::rules::{collect_active_exit_ids, describe_outbound_label};
use crate::telemetry::{AlertSeverity, CompileAlert, GlobalBypassWarning};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct CompiledExitInfo {
    pub exit_id: String,
    pub exit_fingerprint: String,
    pub display_name: String,
    pub selector_group: String,
    pub paths: Vec<CompiledPath>,
    pub default_path_obj: String,
    pub relay_names: Vec<String>,
    pub relay_probes: Vec<(String, String)>,
    pub relay_proxy_map: HashMap<(String, String), String>,
    pub subscription_proxy_map: HashMap<String, Vec<(String, String)>>,
    pub paused: bool,
    pub strict_manual_only: bool,
    pub healthy: bool,
}

#[derive(Debug, Clone)]
pub struct CompilationOutput {
    pub config: Mapping,
    pub active_exit_ids: BTreeSet<String>,
    pub compiled_exits: HashMap<String, CompiledExitInfo>,
    pub desired_selections: Vec<(String, String)>,
    pub alerts: Vec<CompileAlert>,
    pub global_bypass_warning: Option<GlobalBypassWarning>,
    pub rule_index: CompiledRuleIndex,
}

pub fn compile_mode_2a(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_port: u16,
) -> Result<CompilationOutput, ChainError> {
    compile_workspace(workspace, pool, probe_port)
}

pub fn compile_workspace(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_port: u16,
) -> Result<CompilationOutput, ChainError> {
    compile_workspace_with_hints(workspace, pool, &[probe_port], &CompilePathHints::default())
}

pub fn compile_workspace_with_hints(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_ports: &[u16],
    hints: &CompilePathHints,
) -> Result<CompilationOutput, ChainError> {
    validate_workspace_exits(workspace, pool)?;
    let pool_with_groups = pool.clone().with_custom_groups(&workspace.custom_groups);
    let pool = &pool_with_groups;
    let mut alerts = Vec::new();

    let active_exit_ids = collect_active_exit_ids(workspace);
    let mut compiled_proxies = build_physical_proxies(pool);
    let mut proxy_groups = Vec::new();
    let mut compiled_exits = HashMap::new();
    let mut healthy_exits = HashSet::new();
    let mut probe_members = Vec::new();
    let mut exit_names = HashMap::new();
    let mut desired_selections = Vec::new();

    for exit in &workspace.chain_exits {
        exit_names.insert(exit.id.clone(), exit.display_name.clone());
        let info = compile_single_exit(
            exit,
            pool,
            &[],
            hints,
            &mut compiled_proxies,
            &mut proxy_groups,
            &mut probe_members,
            &mut alerts,
        );
        if info.healthy {
            healthy_exits.insert(exit.id.clone());
        }
        desired_selections.push((info.selector_group.clone(), info.default_path_obj.clone()));
        compiled_exits.insert(exit.id.clone(), info);
    }

    let (config, rule_index) = finalize_mode_2a_config(
        workspace,
        pool,
        probe_ports,
        compiled_proxies,
        proxy_groups,
        probe_members,
        &compiled_exits,
        &healthy_exits,
        &mut desired_selections,
        &mut alerts,
    );
    let global_bypass_warning = detect_global_bypass_warning(workspace, &exit_names);

    Ok(CompilationOutput {
        config,
        active_exit_ids,
        compiled_exits,
        desired_selections,
        alerts,
        global_bypass_warning,
        rule_index,
    })
}

fn validate_workspace_exits(workspace: &ChainWorkspaceConfig, pool: &AssetPool) -> Result<(), ChainError> {
    let pool_with_groups = pool.clone().with_custom_groups(&workspace.custom_groups);
    let mut seen_exit_ids = HashSet::new();
    for exit in &workspace.chain_exits {
        if !seen_exit_ids.insert(exit.id.as_str()) {
            return Err(ChainError::DuplicateExitId {
                exit_id: exit.id.clone(),
            });
        }
        validate_exit_dag_with_pool(exit, &pool_with_groups)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn compile_single_exit(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    workspace_excluded: &[String],
    hints: &CompilePathHints,
    compiled_proxies: &mut Vec<Value>,
    proxy_groups: &mut Vec<Value>,
    probe_members: &mut Vec<String>,
    alerts: &mut Vec<CompileAlert>,
) -> CompiledExitInfo {
    let selector_group = format!("{RESERVED_OBJECT_PREFIX}{}.sel", exit.id);
    let Some(exit_phys) = pool.find_node(&exit.exit_node) else {
        alerts.push(CompileAlert {
            code: "EXIT_NODE_MISSING".to_owned(),
            severity: AlertSeverity::Error,
            message: format!(
                "Fixed exit '{}' node '{}' is missing; sealed to REJECT",
                exit.display_name, exit.exit_node.display_name
            ),
            exit_id: Some(exit.id.clone()),
            claim_id: None,
        });
        proxy_groups.push(hidden_select_group(&selector_group, &[String::from("REJECT")]));
        return empty_unhealthy_exit(exit, selector_group);
    };

    let paths = build_exit_paths_with_hints(exit, pool, workspace_excluded, hints);
    if paths.is_empty() {
        alerts.push(CompileAlert {
            code: "EXIT_NO_PATHS".to_owned(),
            severity: AlertSeverity::Error,
            message: format!(
                "Fixed exit '{}' has no available relay or direct paths; sealed to REJECT",
                exit.display_name
            ),
            exit_id: Some(exit.id.clone()),
            claim_id: None,
        });
        proxy_groups.push(hidden_select_group(&selector_group, &[String::from("REJECT")]));
        return empty_unhealthy_exit(exit, selector_group);
    }

    let mut path_objs = Vec::with_capacity(paths.len());
    let mut relay_names_seen = HashSet::new();
    let mut relay_names = Vec::new();
    let mut relay_probes = Vec::new();
    let mut relay_proxy_map = HashMap::new();
    for path in &paths {
        emit_path_proxies(path, exit_phys, pool, compiled_proxies);
        path_objs.push(path.obj_name.clone());
        // Include all healthy exits in _co.probe_sel so manual IP verify / scan works even for dormant exits.
        probe_members.push(path.obj_name.clone());
        for hop in &path.hops {
            if let Some(hop_phys) = pool.find_node(hop) {
                let effective = hop_phys.effective_proxy_name().to_owned();
                relay_proxy_map.insert(
                    (hop_phys.source_id.clone(), hop_phys.fingerprint.clone()),
                    effective.clone(),
                );
                if relay_names_seen.insert(effective.clone()) {
                    relay_names.push(effective.clone());
                    relay_probes.push((hop_phys.entry_domain.clone(), effective));
                }
            }
        }
    }
    probe_members.extend(relay_names.iter().cloned());

    let mut sub_ids: HashSet<String> = paths
        .iter()
        .flat_map(|p| p.hops.iter().map(|h| h.source_id.clone()))
        .collect();
    for src in exit
        .relay_pool
        .tier1_sources
        .iter()
        .chain(exit.relay_pool.tier2_sources.iter())
    {
        match src {
            crate::model::RelaySourceItem::Node { node } => {
                sub_ids.insert(node.source_id.clone());
            }
            crate::model::RelaySourceItem::Subscription { source_id, .. }
            | crate::model::RelaySourceItem::Group { source_id, .. } => {
                sub_ids.insert(source_id.clone());
            }
            crate::model::RelaySourceItem::CustomGroup { group_id, .. } => {
                for m in pool.custom_group_members(group_id) {
                    sub_ids.insert(m.source_id.clone());
                }
            }
            crate::model::RelaySourceItem::CustomPackage { nodes, .. } => {
                for m in nodes {
                    sub_ids.insert(m.source_id.clone());
                }
            }
        }
    }
    let mut subscription_proxy_map = HashMap::new();
    for source_id in sub_ids {
        let Some(sub) = pool.subscription(&source_id) else {
            continue;
        };
        let mut seen_fp = HashSet::new();
        let entries: Vec<(String, String)> = sub
            .nodes
            .iter()
            .filter(|n| {
                !(n.source_id == exit_phys.source_id && n.fingerprint == exit_phys.fingerprint)
                    && !crate::pool_slots::is_loopback_host(&n.entry_domain)
                    && seen_fp.insert(n.fingerprint.clone())
            })
            .map(|n| (n.fingerprint.clone(), n.effective_proxy_name().to_owned()))
            .collect();
        if !entries.is_empty() {
            subscription_proxy_map.insert(source_id, entries);
        }
    }

    let default_path_obj = path_objs.first().cloned().unwrap_or_else(|| "REJECT".to_owned());
    proxy_groups.push(hidden_select_group(&selector_group, &path_objs));

    CompiledExitInfo {
        exit_id: exit.id.clone(),
        exit_fingerprint: exit_phys.fingerprint.clone(),
        display_name: exit.display_name.clone(),
        selector_group,
        paths,
        default_path_obj,
        relay_names,
        relay_probes,
        relay_proxy_map,
        subscription_proxy_map,
        paused: exit.paused,
        strict_manual_only: exit.manual_route.strict_manual_only,
        healthy: true,
    }
}

fn empty_unhealthy_exit(exit: &ChainExitConfig, selector_group: String) -> CompiledExitInfo {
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

fn detect_global_bypass_warning(
    workspace: &ChainWorkspaceConfig,
    exit_names: &HashMap<String, String>,
) -> Option<GlobalBypassWarning> {
    if workspace.routing.mode != RoutingMode::Global {
        return None;
    }
    let bypassed: Vec<String> = workspace
        .routing
        .layer1_claims
        .iter()
        .filter(|claim| claim.enabled)
        .filter_map(|claim| match &claim.target {
            ClaimTarget::ChainExit { exit_id } => {
                let differs = !matches!(
                    &workspace.routing.global_outbound,
                    OutboundTarget::ChainExit { exit_id: g } if g == exit_id
                );
                differs.then(|| claim.name.clone())
            }
            ClaimTarget::RegularNode { .. } => None,
            ClaimTarget::CustomGroup { group_id } => {
                if matches!(
                    &workspace.routing.global_outbound,
                    OutboundTarget::CustomGroup { group_id: g } if g == group_id
                ) {
                    return None;
                }
                let refs_other_exit = workspace
                    .custom_groups
                    .iter()
                    .find(|g| &g.id == group_id)
                    .is_some_and(|group| {
                        group.exit_ids.iter().any(|eid| {
                            !matches!(
                                &workspace.routing.global_outbound,
                                OutboundTarget::ChainExit { exit_id: g } if g == eid
                            )
                        })
                    });
                (claim.fail_policy == FailPolicy::FailClosed || refs_other_exit).then(|| claim.name.clone())
            }
            ClaimTarget::SourceGroup { .. } => {
                (claim.fail_policy == FailPolicy::FailClosed).then(|| claim.name.clone())
            }
        })
        .collect();
    if bypassed.is_empty() {
        return None;
    }
    Some(GlobalBypassWarning {
        active_global_label: describe_outbound_label(&workspace.routing.global_outbound, exit_names),
        bypassed_claim_names: bypassed,
    })
}
