use crate::core::chain_gateway::{TauriMihomoGateway, read_workspace_from_disk};
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{
    CompiledRuleIndex, CustomProxyGroup, ExitGuardEngine, ExitIpCheckResult, ManualScanReport, OutboundTarget,
    ProbeSettings, SubscriptionRulesPreview, SystemClock, preview_extracted_rules,
};
use clash_verge_logging::{Type, logging};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(crate) struct ScanRegistry {
    active: Mutex<HashMap<String, CancellationToken>>,
    initial_probe: Mutex<Option<CancellationToken>>,
}

impl ScanRegistry {
    pub(crate) async fn restart_initial_probe(
        &self,
        guard: Arc<ExitGuardEngine<TauriMihomoGateway, SystemClock>>,
        parent_token: CancellationToken,
        ready_proxy: Option<String>,
    ) {
        let token = parent_token.child_token();
        let prev = self.initial_probe.lock().await.replace(token.clone());
        if let Some(prev) = prev {
            prev.cancel();
        }
        let target_proxy = ready_proxy.unwrap_or_else(|| "_co.probe_sel".to_string());
        tokio::spawn(async move {
            for _ in 0..12 {
                if Handle::mihomo().get_proxy_by_name(&target_proxy).await.is_ok() {
                    break;
                }
                tokio::select! {
                    biased;
                    () = token.cancelled() => return,
                    () = tokio::time::sleep(Duration::from_millis(250)) => {}
                }
            }
            if token.is_cancelled() {
                return;
            }
            logging!(info, Type::Core, "Running initial board exit probe");
            guard.probe_board_exits_initial(token).await;
            logging!(info, Type::Core, "Initial board exit probe completed");
        });
    }

    pub(crate) async fn cancel_initial_probe(&self) {
        let prev = self.initial_probe.lock().await.take();
        if let Some(prev) = prev {
            prev.cancel();
        }
    }
    pub(crate) async fn begin(&self, exit_id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        let prev = {
            let mut map = self.active.lock().await;
            map.insert(exit_id.to_owned(), token.clone())
        };
        if let Some(prev) = prev {
            prev.cancel();
        }
        token
    }

    pub(crate) async fn cancel(&self, exit_id: &str) {
        let token = self.active.lock().await.remove(exit_id);
        if let Some(token) = token {
            token.cancel();
        }
    }

    pub(crate) async fn finish(&self, exit_id: &str) {
        self.active.lock().await.remove(exit_id);
    }
}

impl ChainRuntimeService {
    pub async fn load_workspace_early(&self) {
        match read_workspace_from_disk().await {
            Ok(Some(ws)) => *self.workspace.write().await = ws,
            Ok(None) => {}
            Err(err) => logging!(warn, Type::Config, "Failed to load chain_outbound.yaml: {err:#}"),
        }
    }

    pub async fn scan_exit(&self, exit_id: &str) -> anyhow::Result<ManualScanReport> {
        let token = self.scans.begin(exit_id).await;
        let result = self
            .guard
            .scan_exit_with_progress(exit_id, token, Handle::notify_chain_scan_progress)
            .await;
        self.scans.finish(exit_id).await;
        Ok(result?)
    }

    pub async fn cancel_scan(&self, exit_id: &str) {
        self.scans.cancel(exit_id).await;
    }

    pub async fn set_inspected_exit(&self, exit_id: Option<String>) {
        self.guard.set_inspected_exit_id(exit_id).await;
        Handle::notify_chain_state_changed();
    }

    pub async fn apply_scanned_path(&self, exit_id: &str, path_obj: &str) -> anyhow::Result<ChainSnapshotView> {
        self.guard.apply_path_override(exit_id, path_obj).await?;
        Handle::notify_chain_state_changed();
        self.snapshot().await
    }

    pub async fn set_excluded_relay_nodes(&self, excluded: Vec<String>) -> anyhow::Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            ws.excluded_relay_nodes = excluded;
            Ok(())
        })
        .await
    }

    pub async fn set_subscription_excluded_nodes(&self, excluded: Vec<String>) -> anyhow::Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            ws.subscription_excluded_nodes = excluded;
            Ok(())
        })
        .await
    }

    pub async fn save_custom_proxy_groups(&self, groups: Vec<CustomProxyGroup>) -> anyhow::Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            let valid_ids: HashSet<String> = groups.iter().map(|g| g.id.clone()).collect();
            if matches!(&ws.routing.default_outbound, OutboundTarget::CustomGroup { group_id } if !valid_ids.contains(group_id)) {
                ws.routing.default_outbound = OutboundTarget::Direct;
            }
            if matches!(&ws.routing.global_outbound, OutboundTarget::CustomGroup { group_id } if !valid_ids.contains(group_id)) {
                ws.routing.global_outbound = OutboundTarget::Direct;
            }
            let keep_src = |src: &chain_outbound::RelaySourceItem| {
                !matches!(src, chain_outbound::RelaySourceItem::CustomGroup { group_id, .. } if !valid_ids.contains(group_id))
            };
            let keep_edge = |edge: &chain_outbound::ManualGraphEdge| {
                let from_ok = !matches!(&edge.from, chain_outbound::GraphEndpoint::CustomGroup { group_id, .. } if !valid_ids.contains(group_id));
                let to_ok = !matches!(&edge.to, chain_outbound::GraphEndpoint::CustomGroup { group_id, .. } if !valid_ids.contains(group_id));
                from_ok && to_ok
            };
            for board in &mut ws.boards {
                board.relay_pool.tier1_sources.retain(keep_src);
                board.relay_pool.tier2_sources.retain(keep_src);
                board.shared_edges.retain(keep_edge);
            }
            for exit in &mut ws.chain_exits {
                exit.relay_pool.tier1_sources.retain(keep_src);
                exit.relay_pool.tier2_sources.retain(keep_src);
                exit.manual_route.edges.retain(keep_edge);
            }
            ws.custom_groups = groups;
            Ok(())
        })
        .await
    }

    pub async fn save_probe_settings(&self, probe: ProbeSettings) -> anyhow::Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            ws.probe = probe;
            Ok(())
        })
        .await
    }

    pub async fn toggle_exit_pause(&self, exit_id: &str, paused: bool) -> anyhow::Result<ChainSnapshotView> {
        self.mutate_workspace(|ws| {
            let exit = ws
                .chain_exits
                .iter_mut()
                .find(|e| e.id == exit_id)
                .ok_or_else(|| anyhow::anyhow!("chain exit '{exit_id}' not found"))?;
            exit.paused = paused;
            Ok(())
        })
        .await
    }

    pub async fn verify_exit_ip(&self, exit_id: &str) -> anyhow::Result<ExitIpCheckResult> {
        Ok(self.guard.verify_exit_ip(exit_id).await?)
    }

    pub async fn delete_exit(&self, exit_id: &str) -> anyhow::Result<ChainSnapshotView> {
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
            for group in &mut ws.custom_groups {
                group.exit_ids.retain(|id| id != exit_id);
            }
            Ok(())
        })
        .await
    }

    pub(crate) async fn last_rule_index(&self) -> Option<CompiledRuleIndex> {
        self.last_compilation
            .read()
            .await
            .as_ref()
            .map(|c| c.rule_index.clone())
    }

    pub(crate) async fn preview_subscription_rules(
        &self,
        source_id: &str,
        limit: Option<u32>,
    ) -> Result<SubscriptionRulesPreview, String> {
        let sub = self
            .asset_pool
            .read()
            .await
            .subscription(source_id)
            .cloned()
            .ok_or_else(|| format!("subscription '{source_id}' not found"))?;
        let max_rules = limit.map_or(200, |v| usize::try_from(v).unwrap_or(200).clamp(1, 500));
        Ok(preview_extracted_rules(&sub, max_rules))
    }
}
