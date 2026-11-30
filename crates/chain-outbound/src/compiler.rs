use crate::asset::AssetPool;
use crate::dag::{CompiledPath, validate_exit_dag_with_pool};
use crate::emit::{
    assemble_mihomo_mapping, build_default_outbound_group, build_global_group, build_physical_proxies,
    build_probe_group, emit_path_proxies, select_group,
};
use crate::error::ChainError;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainExitConfig, ChainWorkspaceConfig, ClaimTarget, Layer2Engine, OutboundTarget, RoutingMode};
use crate::prune::build_exit_paths;
use crate::rules::{build_managed_dns, build_mode_2a_rules, collect_active_exit_ids, describe_outbound_label};
use crate::telemetry::{AlertSeverity, CompileAlert, GlobalBypassWarning};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct CompiledExitInfo {
    pub exit_id: String,
    pub display_name: String,
    pub selector_group: String,
    pub paths: Vec<CompiledPath>,
    pub default_path_obj: String,
    pub relay_names: Vec<String>,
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
}

pub fn compile_mode_2a(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_port: u16,
) -> Result<CompilationOutput, ChainError> {
    if matches!(
        workspace.routing.layer2_engine,
        Layer2Engine::PrimarySubscription { .. }
    ) {
        return Err(ChainError::UnsupportedEngine {
            reason: "PrimarySubscription (Mode 2B) is scheduled for L1; use Builtin (Mode 2A) in L0".to_owned(),
        });
    }

    let mut seen_exit_ids = HashSet::new();
    for exit in &workspace.chain_exits {
        if !seen_exit_ids.insert(exit.id.as_str()) {
            return Err(ChainError::DuplicateExitId {
                exit_id: exit.id.clone(),
            });
        }
        validate_exit_dag_with_pool(exit, pool)?;
    }

    let active_exit_ids = collect_active_exit_ids(workspace);
    let mut alerts = Vec::new();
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
            active_exit_ids.contains(&exit.id),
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

    let visible_outbounds = build_visible_outbounds(&workspace.chain_exits, &compiled_exits, pool);
    let default_target = resolve_outbound_target(
        &workspace.routing.default_outbound,
        &healthy_exits,
        pool,
        &mut alerts,
        "DEFAULT_OUTBOUND_FAIL_CLOSED",
    );
    let global_target = resolve_outbound_target(
        &workspace.routing.global_outbound,
        &healthy_exits,
        pool,
        &mut alerts,
        "GLOBAL_OUTBOUND_FAIL_CLOSED",
    );

    proxy_groups.push(build_default_outbound_group(&visible_outbounds, &default_target));
    proxy_groups.push(build_global_group(&visible_outbounds, &global_target));
    proxy_groups.push(build_probe_group(probe_members, pool));

    desired_selections.push((
        format!("{RESERVED_OBJECT_PREFIX}default_outbound"),
        default_target.clone(),
    ));
    desired_selections.push(("GLOBAL".to_owned(), global_target));

    let rules = build_mode_2a_rules(workspace, pool, &healthy_exits, &default_target, &mut alerts);
    let config = assemble_mihomo_mapping(
        workspace.routing.mode,
        probe_port,
        compiled_proxies,
        proxy_groups,
        build_managed_dns(pool),
        rules,
    );
    let global_bypass_warning = detect_global_bypass_warning(workspace, &exit_names);

    Ok(CompilationOutput {
        config,
        active_exit_ids,
        compiled_exits,
        desired_selections,
        alerts,
        global_bypass_warning,
    })
}

fn compile_single_exit(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    is_active: bool,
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
        proxy_groups.push(select_group(&selector_group, &[String::from("REJECT")]));
        return empty_unhealthy_exit(exit, selector_group);
    };

    let paths = build_exit_paths(exit, pool);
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
        proxy_groups.push(select_group(&selector_group, &[String::from("REJECT")]));
        return empty_unhealthy_exit(exit, selector_group);
    }

    let mut path_objs = Vec::with_capacity(paths.len());
    let mut relay_names_seen = HashSet::new();
    let mut relay_names = Vec::new();
    for path in &paths {
        emit_path_proxies(path, exit_phys, pool, compiled_proxies);
        path_objs.push(path.obj_name.clone());
        if is_active {
            probe_members.push(path.obj_name.clone());
        }
        for hop in &path.hops {
            if let Some(hop_phys) = pool.find_node(hop)
                && relay_names_seen.insert(hop_phys.namespaced_name.clone())
            {
                relay_names.push(hop_phys.namespaced_name.clone());
            }
        }
    }
    if is_active {
        probe_members.extend(relay_names.iter().cloned());
    }

    let default_path_obj = path_objs.first().cloned().unwrap_or_else(|| "REJECT".to_owned());
    proxy_groups.push(select_group(&selector_group, &path_objs));

    CompiledExitInfo {
        exit_id: exit.id.clone(),
        display_name: exit.display_name.clone(),
        selector_group,
        paths,
        default_path_obj,
        relay_names,
        paused: exit.paused,
        strict_manual_only: exit.manual_route.strict_manual_only,
        healthy: true,
    }
}

fn empty_unhealthy_exit(exit: &ChainExitConfig, selector_group: String) -> CompiledExitInfo {
    CompiledExitInfo {
        exit_id: exit.id.clone(),
        display_name: exit.display_name.clone(),
        selector_group,
        paths: Vec::new(),
        default_path_obj: "REJECT".to_owned(),
        relay_names: Vec::new(),
        paused: exit.paused,
        strict_manual_only: exit.manual_route.strict_manual_only,
        healthy: false,
    }
}

fn build_visible_outbounds(
    exits: &[ChainExitConfig],
    compiled_exits: &HashMap<String, CompiledExitInfo>,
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
    for node in pool.all_nodes() {
        members.push(node.namespaced_name.clone());
    }
    members.push("DIRECT".to_owned());
    members
}

fn resolve_outbound_target(
    target: &OutboundTarget,
    healthy_exits: &HashSet<String>,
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
            });
            "REJECT".to_owned()
        }
        OutboundTarget::RegularNode { node } => pool
            .find_node(node)
            .map_or_else(|| "DIRECT".to_owned(), |phys| phys.namespaced_name.clone()),
        OutboundTarget::Direct => "DIRECT".to_owned(),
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
