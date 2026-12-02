use crate::config::{Config, IProfiles};
use crate::core::CoreManager;
use crate::core::chain_gateway::{
    TauriMihomoGateway, allocate_probe_port, load_asset_pool, overlay_compiled_mapping, persist_workspace,
};
use crate::core::chain_scan::ScanRegistry;
use crate::core::manager::RunningMode;
use crate::core::notify::{Refresh, announce, handle::Handle};
use crate::process::AsyncHandler;
use crate::singleton;
use anyhow::Result;
use chain_outbound::{
    AssetPool, BudgetStatusView, ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, CompilationOutput,
    CompileAlert, ExitGuardEngine, ExitTelemetry, GlobalBypassWarning, GuardSupervisor, OutboundTarget, ProbeSettings,
    RoutingMode, SubscriptionSummary, SystemClock, compile_workspace, rebind_workspace, validate_exit_dag_with_pool,
};
use clash_verge_logging::{Type, logging, logging_error};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChainSnapshotView {
    pub workspace: ChainWorkspaceConfig,
    pub subscriptions: Vec<SubscriptionSummary>,
    pub active_exit_ids: Vec<String>,
    pub telemetry: HashMap<String, ExitTelemetry>,
    pub alerts: Vec<CompileAlert>,
    pub global_bypass_warning: Option<GlobalBypassWarning>,
    pub probe_port: u16,
    pub budget: BudgetStatusView,
}

pub struct ChainRuntimeService {
    probe_port: u16,
    pub(crate) workspace: RwLock<ChainWorkspaceConfig>,
    pub(crate) asset_pool: RwLock<AssetPool>,
    pub(crate) last_compilation: RwLock<Option<CompilationOutput>>,
    pub(crate) guard: Arc<ExitGuardEngine<TauriMihomoGateway, SystemClock>>,
    supervisor: GuardSupervisor,
    pub(crate) scans: ScanRegistry,
    lifecycle_token: parking_lot::Mutex<CancellationToken>,
}

impl ChainRuntimeService {
    fn new() -> Self {
        let probe_port = allocate_probe_port();
        let gateway = Arc::new(TauriMihomoGateway::new(probe_port));
        let clock = Arc::new(SystemClock);
        let guard = Arc::new(ExitGuardEngine::new(gateway, clock, ProbeSettings::default()));
        Self {
            probe_port,
            workspace: RwLock::new(ChainWorkspaceConfig::default()),
            asset_pool: RwLock::new(AssetPool::default()),
            last_compilation: RwLock::new(None),
            guard,
            supervisor: GuardSupervisor::new(),
            scans: ScanRegistry::default(),
            lifecycle_token: parking_lot::Mutex::new(CancellationToken::new()),
        }
    }

    pub async fn init(&self) {
        self.load_workspace_early().await;
        self.init_l3_history_and_network().await;
        let token = self.lifecycle_token.lock().child_token();
        self.spawn_l3_telemetry_forwarder(token);
        if let Err(err) = self.rebuild_from_current_profiles().await {
            logging!(warn, Type::Core, "Initial chain-outbound rebuild skipped: {err:#}");
        }
        let ready = Self::first_healthy_selector(self.last_compilation.read().await.as_ref());
        let check_name = ready.as_deref().unwrap_or("_co.probe_sel");
        if !matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning)
            && Handle::mihomo().get_proxy_by_name(check_name).await.is_err()
        {
            let _ = CoreManager::global().update_config_forced().await;
        }
        self.sync_after_core_reload().await;
    }

    fn first_healthy_selector(compiled: Option<&CompilationOutput>) -> Option<String> {
        compiled
            .and_then(|c| c.compiled_exits.values().find(|e| e.healthy))
            .map(|e| e.selector_group.clone())
    }

    /// Cancels all Guard and telemetry background tasks synchronously on app exit.
    pub fn shutdown_sync(&self) {
        let mut guard = self.lifecycle_token.lock();
        guard.cancel();
        *guard = CancellationToken::new();
    }

    pub async fn compile_into_runtime(&self, profiles: &IProfiles, mut base_config: Mapping) -> Result<Mapping> {
        let pool = load_asset_pool(profiles).await?;
        let mut workspace = self.workspace.read().await.clone();
        let mut alerts = rebind_workspace(&mut workspace, &pool);
        let compiled = compile_workspace(&workspace, &pool, self.probe_port)?;
        alerts.extend(compiled.alerts.clone());

        let mut stored_compiled = compiled.clone();
        stored_compiled.alerts = alerts;

        overlay_compiled_mapping(&mut base_config, &compiled.config);
        *self.asset_pool.write().await = pool;
        *self.workspace.write().await = workspace;
        *self.last_compilation.write().await = Some(stored_compiled);
        Ok(base_config)
    }

    pub async fn sync_after_core_reload(&self) {
        let compiled = self.last_compilation.read().await.clone();
        let Some(compiled) = compiled else {
            return;
        };
        let probe = self.workspace.read().await.probe.clone();
        self.guard.sync_compilation(&compiled, probe.clone()).await;

        if !matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
            let mihomo = Handle::mihomo();
            let telemetry = self.guard.snapshot_telemetry().await;
            for (group, default_target) in &compiled.desired_selections {
                let target = group
                    .strip_prefix("_co.")
                    .and_then(|s| s.strip_suffix(".sel"))
                    .and_then(|id| telemetry.get(id))
                    .and_then(|t| t.active_path_obj.as_deref())
                    .unwrap_or(default_target.as_str());
                if let Err(err) = mihomo.select_node_for_group(group, target).await {
                    logging!(
                        warn,
                        Type::Core,
                        "Failed to sync mihomo group {group} -> {target}: {err}"
                    );
                }
            }
        }

        if probe.enabled {
            let active_unpaused: BTreeSet<String> = compiled
                .active_exit_ids
                .iter()
                .filter(|id| compiled.compiled_exits.get(*id).is_some_and(|e| !e.paused && e.healthy))
                .cloned()
                .collect();
            let guard_token = self.lifecycle_token.lock().child_token();
            if !matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
                self.scans
                    .restart_initial_probe(
                        Arc::clone(&self.guard),
                        guard_token.child_token(),
                        Self::first_healthy_selector(Some(&compiled)),
                    )
                    .await;
            }
            self.supervisor
                .restart_with_token(
                    Arc::clone(&self.guard),
                    &active_unpaused,
                    probe.guard_interval_secs,
                    guard_token,
                )
                .await;
        } else {
            self.scans.cancel_initial_probe().await;
            self.supervisor.stop().await;
        }
        Handle::notify_chain_state_changed();
        AsyncHandler::spawn(|| async {
            if !Handle::global().is_exiting() {
                Self::global().refresh_network_and_persist_history().await;
                let tray = crate::core::tray::Tray::global();
                logging_error!(Type::Tray, tray.update_menu().await);
                logging_error!(Type::Tray, tray.update_tooltip().await);
            }
        });
    }

    pub async fn snapshot(&self) -> Result<ChainSnapshotView> {
        if self.last_compilation.read().await.is_none() {
            let _ = self.rebuild_from_current_profiles().await;
        }
        let workspace = self.workspace.read().await.clone();
        let subscriptions = self.asset_pool.read().await.summaries();
        let compiled = self.last_compilation.read().await.clone();
        let telemetry = self.guard.snapshot_telemetry().await;
        let active_from_guard = self.guard.active_exit_ids_snapshot().await;
        let budget = self.guard.budget_status().await;
        let (active_exit_ids, alerts, global_bypass_warning) = compiled.map_or_else(
            || (Vec::new(), Vec::new(), None),
            |c| {
                let ids: Vec<String> = if active_from_guard.is_empty() {
                    c.active_exit_ids.into_iter().collect()
                } else {
                    active_from_guard.into_iter().collect()
                };
                (ids, c.alerts, c.global_bypass_warning)
            },
        );

        Ok(ChainSnapshotView {
            workspace,
            subscriptions,
            active_exit_ids,
            telemetry,
            alerts,
            global_bypass_warning,
            probe_port: self.probe_port,
            budget,
        })
    }

    pub async fn save_routing(&self, routing: ClientRoutingConfig) -> Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            ws.routing = routing;
            Ok(())
        })
        .await
    }

    pub async fn switch_default_outbound(&self, target: OutboundTarget) -> Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            match ws.routing.mode {
                RoutingMode::Rule => ws.routing.default_outbound = target,
                RoutingMode::Global => ws.routing.global_outbound = target,
            }
            Ok(())
        })
        .await
    }

    pub async fn switch_routing_mode(&self, mode: RoutingMode) -> Result<ChainSnapshotView> {
        let view = self
            .mutate_workspace(|ws| {
                ws.routing.mode = mode;
                Ok(())
            })
            .await?;
        let mode_str = match mode {
            RoutingMode::Rule => "rule",
            RoutingMode::Global => "global",
        };
        let mut mapping = Mapping::new();
        mapping.insert(Value::from("mode"), Value::from(mode_str));
        let clash = Config::clash().await;
        clash.edit_draft(|d| d.patch_config(&mapping));
        clash.apply();
        if let Err(err) = clash.data_arc().save_config().await {
            logging!(warn, Type::Config, "Failed to persist clash mode: {err:#}");
        }
        announce(Refresh::Clash);
        Ok(view)
    }

    pub async fn upsert_exit(&self, exit: ChainExitConfig) -> Result<ChainSnapshotView> {
        let pool = self.asset_pool.read().await.clone();
        validate_exit_dag_with_pool(&exit, &pool)?;
        self.mutate_workspace(move |ws| {
            let synced_board = ws.boards.iter_mut().find(|b| b.id == exit.board_id).map(|board| {
                board.relay_pool = exit.relay_pool.clone();
                board.shared_edges = chain_outbound::model::extract_shared_edges(&exit.manual_route.edges);
                board.clone()
            });
            if let Some(board) = &synced_board {
                for sibling in &mut ws.chain_exits {
                    if sibling.board_id == exit.board_id && sibling.id != exit.id {
                        board.sync_to_exit(sibling);
                    }
                }
            }
            if let Some(slot) = ws.chain_exits.iter_mut().find(|e| e.id == exit.id) {
                *slot = exit;
            } else {
                ws.chain_exits.push(exit);
            }
            Ok(())
        })
        .await
    }

    pub async fn delete_exit(&self, exit_id: &str) -> Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            let before = ws.chain_exits.len();
            ws.chain_exits.retain(|e| e.id != exit_id);
            if ws.chain_exits.len() == before {
                anyhow::bail!("chain exit '{exit_id}' not found");
            }
            if matches!(&ws.routing.default_outbound, OutboundTarget::ChainExit { exit_id: id } if id == exit_id) {
                ws.routing.default_outbound = OutboundTarget::Direct;
            }
            if matches!(&ws.routing.global_outbound, OutboundTarget::ChainExit { exit_id: id } if id == exit_id) {
                ws.routing.global_outbound = OutboundTarget::Direct;
            }
            Ok(())
        })
        .await
    }

    pub async fn toggle_exit_pause(&self, exit_id: &str, paused: bool) -> Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            let Some(exit) = ws.chain_exits.iter_mut().find(|e| e.id == exit_id) else {
                anyhow::bail!("chain exit '{exit_id}' not found");
            };
            exit.paused = paused;
            Ok(())
        })
        .await
    }

    pub(crate) async fn mutate_workspace<F>(&self, f: F) -> Result<ChainSnapshotView>
    where
        F: FnOnce(&mut ChainWorkspaceConfig) -> Result<()>,
    {
        let pool = load_asset_pool(&Config::profiles().await.latest_arc()).await?;
        let prev_workspace = self.workspace.read().await.clone();
        let prev_pool = self.asset_pool.read().await.clone();
        let mut candidate = prev_workspace.clone();
        f(&mut candidate)?;
        let _ = compile_workspace(&candidate, &pool, self.probe_port)?;

        persist_workspace(&candidate).await?;
        *self.asset_pool.write().await = pool;
        *self.workspace.write().await = candidate;

        self.apply_or_rollback_workspace(prev_workspace, prev_pool).await?;
        self.sync_after_core_reload().await;
        self.snapshot().await
    }

    pub(crate) async fn rebuild_from_current_profiles(&self) -> Result<()> {
        let profiles = Config::profiles().await.latest_arc();
        let pool = load_asset_pool(&profiles).await?;
        let mut ws = self.workspace.read().await.clone();
        let mut alerts = rebind_workspace(&mut ws, &pool);
        let compiled = compile_workspace(&ws, &pool, self.probe_port)?;
        alerts.extend(compiled.alerts.clone());
        let mut stored = compiled;
        stored.alerts = alerts;

        *self.asset_pool.write().await = pool;
        *self.workspace.write().await = ws;
        *self.last_compilation.write().await = Some(stored);
        Ok(())
    }
}

singleton!(ChainRuntimeService, CHAIN_RUNTIME_SERVICE);
