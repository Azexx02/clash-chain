use crate::config::{
    PrfItem,
    profiles::{create_profile, save_committed_profiles},
};
use crate::core::chain_gateway::persist_workspace;
use crate::core::chain_runtime::ChainRuntimeService;
use crate::core::manager::RunningMode;
use crate::core::notify::{Refresh, announce};
use crate::core::{CoreManager, handle::Handle, timer::Timer};
use crate::process::AsyncHandler;
use crate::utils::dirs;
use anyhow::{Context as _, Result};
use chain_outbound::{
    AssetPool, ChainExitConfig, ChainWorkspaceConfig, HistoryStore, NodeRef, OutboundTarget, WorkbenchBoard,
    validate_exit_dag_with_pool,
};
use clash_verge_logging::{Type, logging, logging_error};
use futures::stream::{self, StreamExt as _};
use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig as _};
use serde_yaml_ng::{Mapping, Value};
use sha2::{Digest as _, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri_plugin_dialog::DialogExt as _;

const CHAIN_HISTORY_FILE: &str = "chain_history.json";

const NODE_DELAY_TIMEOUT_MS: u32 = 5_000;
const NODE_DELAY_CONCURRENCY: usize = 8;

impl ChainRuntimeService {
    /// Rebuilds the compiled chain pool after subscription changes and applies it immediately to the running core.
    pub async fn sync_after_profiles_change(&self) -> Result<()> {
        self.rebuild_from_current_profiles().await?;
        if !matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
            let outcome = CoreManager::global().update_config_forced().await?;
            if !outcome.is_valid() {
                logging!(
                    warn,
                    Type::Config,
                    "Core validation after profile update reported non-valid outcome: {outcome}"
                );
            }
        }
        self.sync_after_core_reload().await;
        Ok(())
    }

    pub async fn import_local_profile_file(&self) -> Result<bool> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        Handle::app_handle()
            .dialog()
            .file()
            .set_title("导入本地 Clash 配置文件")
            .add_filter("Clash YAML", &["yaml", "yml"])
            .pick_file(move |picked| {
                let _ = tx.send(picked.and_then(|fp| fp.into_path().ok()));
            });

        let picked = rx.await.context("local file picker task failed")?;

        let Some(path) = picked else {
            return Ok(false);
        };

        let raw = tokio::fs::read_to_string(&path)
            .await
            .with_context(|| format!("读取配置文件失败: {}", path.display()))?;
        let trimmed_raw = raw.trim_start_matches('\u{feff}');
        let mapping: Mapping = serde_yaml_ng::from_str(trimmed_raw)
            .with_context(|| format!("解析 YAML 失败，请确认文件格式有效: {}", path.display()))?;
        if mapping.get("proxies").and_then(Value::as_sequence).is_none() {
            anyhow::bail!("所选 YAML 文件缺少有效的 `proxies:` 节点列表");
        }

        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("本地配置")
            .to_owned();

        let item = PrfItem {
            itype: Some("local".into()),
            name: Some(name.into()),
            ..PrfItem::default()
        };
        create_profile(&item, Some(trimmed_raw.into())).await?;
        save_committed_profiles().await?;
        logging_error!(Type::Timer, Timer::global().refresh().await);
        announce(Refresh::Profiles);
        self.sync_after_profiles_change().await?;
        Ok(true)
    }

    pub async fn get_node_delays(&self) -> Result<HashMap<String, u32>> {
        if matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
            return Ok(HashMap::new());
        }
        let proxies = Handle::mihomo()
            .get_proxies()
            .await
            .context("读取 mihomo 节点延迟缓存失败")?;
        let pool = self.asset_pool.read().await.clone();

        let mut delays = HashMap::new();
        for node in pool.all_nodes() {
            let eff_name = node.effective_proxy_name();
            let record = proxies.proxies.get(eff_name);
            if let Some(last) = record.and_then(|p| p.history.last())
                && last.delay > 0
                && last.delay < 10_000
            {
                delays.insert(
                    format!("{}:{}", node.source_id, node.fingerprint),
                    u32::from(last.delay),
                );
            }
        }
        Ok(delays)
    }

    pub async fn probe_node_delays(&self, nodes: Vec<NodeRef>) -> Result<HashMap<String, Option<u32>>> {
        if matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
            anyhow::bail!("内核未运行，无法执行节点测速");
        }
        let target_url = self
            .workspace
            .read()
            .await
            .probe
            .targets
            .first()
            .cloned()
            .unwrap_or_else(|| "https://cp.cloudflare.com/generate_204".to_owned());
        if self.asset_pool.read().await.subscriptions().is_empty() {
            self.rebuild_from_current_profiles().await?;
        }
        let pool = self.asset_pool.read().await.clone();

        let mut seen = HashSet::new();
        let mut results = HashMap::new();
        let mut tasks = Vec::new();
        for node in nodes {
            let key = format!("{}:{}", node.source_id, node.fingerprint);
            if !seen.insert(key.clone()) {
                continue;
            }
            if let Some(phys) = pool.find_node(&node) {
                tasks.push((key, phys.effective_proxy_name().to_owned()));
            } else {
                results.insert(key, None);
            }
        }

        let probed: Vec<(String, Option<u32>)> = stream::iter(tasks)
            .map(|(key, proxy_name)| {
                let url = target_url.clone();
                async move {
                    let delay = match Handle::mihomo()
                        .delay_proxy_by_name(&proxy_name, &url, NODE_DELAY_TIMEOUT_MS)
                        .await
                    {
                        Ok(resp) if resp.delay > 0 && resp.delay < 10_000 => Some(resp.delay),
                        _ => None,
                    };
                    (key, delay)
                }
            })
            .buffer_unordered(NODE_DELAY_CONCURRENCY)
            .collect()
            .await;

        results.extend(probed);
        Ok(results)
    }

    pub(crate) async fn apply_or_rollback_workspace(
        &self,
        prev_workspace: ChainWorkspaceConfig,
        prev_pool: AssetPool,
    ) -> Result<()> {
        if matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
            if let Err(err) = self.rebuild_from_current_profiles().await {
                self.restore_workspace_rollback(prev_workspace, prev_pool).await;
                return Err(err);
            }
            return Ok(());
        }
        match CoreManager::global().update_config_forced().await {
            Ok(outcome) if outcome.is_valid() => Ok(()),
            Ok(outcome) => {
                self.restore_workspace_rollback(prev_workspace, prev_pool).await;
                anyhow::bail!("core configuration validation failed: {outcome}");
            }
            Err(err) => {
                self.restore_workspace_rollback(prev_workspace, prev_pool).await;
                Err(err)
            }
        }
    }

    pub(crate) async fn restore_workspace_rollback(&self, prev_workspace: ChainWorkspaceConfig, prev_pool: AssetPool) {
        *self.workspace.write().await = prev_workspace.clone();
        *self.asset_pool.write().await = prev_pool;
        let _ = persist_workspace(&prev_workspace).await;
    }

    pub(crate) async fn init_l3_history_and_network(&self) {
        match read_history_from_disk().await {
            Ok(store) => self.guard.load_history_store(store).await,
            Err(err) => logging!(warn, Type::Config, "Failed to load chain_history.json: {err:#}"),
        }
        self.guard.set_network_id(detect_network_fingerprint()).await;
    }

    pub(crate) async fn refresh_network_and_persist_history(&self) {
        self.guard.set_network_id(detect_network_fingerprint()).await;
        self.persist_history_snapshot().await;
    }

    pub(crate) async fn persist_history_snapshot(&self) {
        let store = self.guard.export_history_store().await;
        if let Err(err) = persist_history_to_disk(&store).await {
            logging!(warn, Type::Config, "Failed to persist chain_history.json: {err:#}");
        }
    }

    pub(crate) fn spawn_l3_telemetry_forwarder(&self, token: tokio_util::sync::CancellationToken) {
        let mut rx = self.guard.subscribe();
        AsyncHandler::spawn(move || async move {
            let mut last_saved: Option<Instant> = None;
            loop {
                tokio::select! {
                    () = token.cancelled() => return,
                    res = rx.changed() => {
                        if res.is_err() {
                            return;
                        }
                        Handle::notify_chain_state_changed();
                        let should_save = last_saved
                            .is_none_or(|ts| ts.elapsed() >= Duration::from_secs(30));
                        if should_save {
                            Self::global().persist_history_snapshot().await;
                            last_saved = Some(Instant::now());
                        }
                    }
                }
            }
        });
    }

    pub async fn save_workbench_boards(
        &self,
        boards: Vec<WorkbenchBoard>,
        mut exits: Vec<ChainExitConfig>,
    ) -> Result<crate::core::chain_runtime::ChainSnapshotView> {
        let groups = self.workspace.read().await.custom_groups.clone();
        let pool = self.asset_pool.read().await.clone().with_custom_groups(&groups);
        let board_map: HashMap<&str, &WorkbenchBoard> = boards.iter().map(|b| (b.id.as_str(), b)).collect();
        for exit in &mut exits {
            if let Some(board) = board_map.get(exit.board_id.as_str()) {
                board.sync_to_exit(exit);
            }
            validate_exit_dag_with_pool(exit, &pool)?;
        }
        let valid_ids: HashSet<String> = exits.iter().map(|e| e.id.clone()).collect();
        self.mutate_workspace(move |ws| {
            ws.boards = boards;
            ws.chain_exits = exits;
            if matches!(&ws.routing.default_outbound, OutboundTarget::ChainExit { exit_id } if !valid_ids.contains(exit_id))
            {
                ws.routing.default_outbound = OutboundTarget::Direct;
            }
            if matches!(&ws.routing.global_outbound, OutboundTarget::ChainExit { exit_id } if !valid_ids.contains(exit_id))
            {
                ws.routing.global_outbound = OutboundTarget::Direct;
            }
            Ok(())
        })
        .await
    }
}

fn history_path() -> Result<PathBuf> {
    Ok(dirs::app_home_dir()?.join(CHAIN_HISTORY_FILE))
}

pub(crate) async fn read_history_from_disk() -> Result<HistoryStore> {
    let path = history_path()?;
    if !path.exists() {
        return Ok(HistoryStore::default());
    }
    let raw = tokio::fs::read_to_string(&path)
        .await
        .with_context(|| format!("reading {}", path.display()))?;
    HistoryStore::from_json_str(&raw).with_context(|| format!("parsing {}", path.display()))
}

pub(crate) async fn persist_history_to_disk(store: &HistoryStore) -> Result<()> {
    let path = history_path()?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let json = store.to_json_string()?;
    tokio::fs::write(&path, json).await?;
    Ok(())
}

pub(crate) fn detect_network_fingerprint() -> String {
    let Ok(interfaces) = NetworkInterface::show() else {
        return "default-net".to_owned();
    };
    let mut tokens = Vec::new();
    for iface in interfaces {
        for addr in iface.addr {
            if let Addr::V4(v4) = addr
                && !v4.ip.is_loopback()
                && !v4.ip.is_link_local()
            {
                let octets = v4.ip.octets();
                let mask = v4.netmask.map_or([255, 255, 255, 0], |m| m.octets());
                tokens.push(format!(
                    "{}={}.{}.{}.{}",
                    iface.name,
                    octets[0] & mask[0],
                    octets[1] & mask[1],
                    octets[2] & mask[2],
                    octets[3] & mask[3]
                ));
            }
        }
    }
    if tokens.is_empty() {
        return "default-net".to_owned();
    }
    tokens.sort();
    tokens.dedup();
    let digest = Sha256::digest(tokens.join("|").as_bytes());
    let mut hex_id = String::with_capacity(20);
    hex_id.push_str("net-");
    for byte in &digest[..8] {
        let _ = write!(&mut hex_id, "{byte:02x}");
    }
    hex_id
}
