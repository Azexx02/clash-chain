use crate::asset::{AssetPool, SubscriptionAsset};
use crate::dag::{CompiledPath, validate_exit_dag_with_pool};
use crate::emit::{build_physical_proxies, emit_path_proxies, select_group};
use crate::error::ChainError;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::mode2b::finalize_config_output;
use crate::model::{ChainExitConfig, ChainWorkspaceConfig, ClaimTarget, Layer2Engine, OutboundTarget, RoutingMode};
use crate::prune::build_exit_paths;
use crate::rules::{collect_active_exit_ids, describe_outbound_label};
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
    pub relay_probes: Vec<(String, String)>,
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
    pub primary_select_groups: Vec<String>,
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
            reason: "PrimarySubscription (Mode 2B) requires compile_workspace".to_owned(),
        });
    }
    compile_workspace(workspace, pool, probe_port)
}

pub fn compile_workspace(
    workspace: &ChainWorkspaceConfig,
    pool: &AssetPool,
    probe_port: u16,
) -> Result<CompilationOutput, ChainError> {
    validate_workspace_exits(workspace, pool)?;
    let mut alerts = Vec::new();
    let primary_sub = resolve_primary_subscription(workspace, pool, &mut alerts);
    let primary_id = primary_sub.map(|sub| sub.source_id.as_str());

    let active_exit_ids = collect_active_exit_ids(workspace);
    let mut compiled_proxies = build_physical_proxies(pool, primary_id);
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
            primary_id,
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

    let (config, primary_select_groups) = finalize_config_output(
        workspace,
        pool,
        probe_port,
        primary_sub,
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
        primary_select_groups,
        alerts,
        global_bypass_warning,
    })
}

fn validate_workspace_exits(workspace: &ChainWorkspaceConfig, pool: &AssetPool) -> Result<(), ChainError> {
    let mut seen_exit_ids = HashSet::new();
    for exit in &workspace.chain_exits {
        if !seen_exit_ids.insert(exit.id.as_str()) {
            return Err(ChainError::DuplicateExitId {
                exit_id: exit.id.clone(),
            });
        }
        validate_exit_dag_with_pool(exit, pool)?;
    }
    Ok(())
}

fn resolve_primary_subscription<'a>(
    workspace: &ChainWorkspaceConfig,
    pool: &'a AssetPool,
    alerts: &mut Vec<CompileAlert>,
) -> Option<&'a SubscriptionAsset> {
    let Layer2Engine::PrimarySubscription { primary_source_id } = &workspace.routing.layer2_engine else {
        return None;
    };
    let found = pool.subscription(primary_source_id);
    if found.is_none() {
        alerts.push(CompileAlert {
            code: "PRIMARY_SUBSCRIPTION_MISSING".to_owned(),
            severity: AlertSeverity::Warning,
            message: format!(
                "Primary subscription '{primary_source_id}' not found; fell back to Builtin Mode 2A rules"
            ),
            exit_id: None,
            claim_id: None,
        });
    }
    found
}

#[allow(clippy::too_many_arguments)]
fn compile_single_exit(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    is_active: bool,
    primary_source_id: Option<&str>,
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
    let mut relay_probes = Vec::new();
    for path in &paths {
        emit_path_proxies(path, exit_phys, pool, primary_source_id, compiled_proxies);
        path_objs.push(path.obj_name.clone());
        if is_active {
            probe_members.push(path.obj_name.clone());
        }
        for hop in &path.hops {
            if let Some(hop_phys) = pool.find_node(hop) {
                let effective = hop_phys.effective_proxy_name(primary_source_id);
                if relay_names_seen.insert(effective.clone()) {
                    relay_names.push(effective.clone());
                    relay_probes.push((hop_phys.entry_domain.clone(), effective));
                }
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
        relay_probes,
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
        relay_probes: Vec::new(),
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
