use crate::config::IProfiles;
use crate::core::chain_scan::stream_throughput_sample;
use crate::core::handle::Handle;
use crate::utils::dirs;
use anyhow::{Context as _, Result};
use async_trait::async_trait;
use chain_outbound::{
    AssetPool, ChainError, ChainWorkspaceConfig, MihomoGateway, PassivePathTraffic, SubscriptionAsset, ThroughputSample,
};
use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig as _};
use serde_yaml_ng::{Mapping, Value};
use std::net::{IpAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;
use tokio::fs;
use tokio::sync::Mutex;

const CHAIN_CONFIG_FILE: &str = "chain_outbound.yaml";
const DEFAULT_PROBE_PORT: u16 = 17899;
const IP_CHECK_TIMEOUT_SECS: u64 = 8;

pub struct TauriMihomoGateway {
    probe_port: u16,
    probe_lock: Mutex<()>,
}

impl TauriMihomoGateway {
    #[must_use]
    pub const fn new(probe_port: u16) -> Self {
        Self {
            probe_port,
            probe_lock: Mutex::const_new(()),
        }
    }
}

#[async_trait]
impl MihomoGateway for TauriMihomoGateway {
    async fn delay_proxy(&self, obj_name: &str, url: &str, timeout_ms: u32) -> Result<u32, ChainError> {
        let resp = Handle::mihomo()
            .delay_proxy_by_name(obj_name, url, timeout_ms)
            .await
            .map_err(|err| ChainError::MihomoGateway {
                operation: "delay_proxy_by_name".to_owned(),
                detail: err.to_string(),
            })?;
        // mihomo signals probe timeout/failure by returning HTTP error JSON parsed into delay == 0.
        if resp.delay == 0 {
            return Err(ChainError::MihomoGateway {
                operation: "delay_proxy_by_name".to_owned(),
                detail: format!("proxy '{obj_name}' timed out probing '{url}'"),
            });
        }
        Ok(resp.delay)
    }

    async fn select_group_proxy(&self, group_name: &str, target_obj: &str) -> Result<(), ChainError> {
        Handle::mihomo()
            .select_node_for_group(group_name, target_obj)
            .await
            .map_err(|err| ChainError::MihomoGateway {
                operation: "select_node_for_group".to_owned(),
                detail: format!("{group_name} -> {target_obj}: {err}"),
            })
    }

    async fn get_group_selected(&self, group_name: &str) -> Result<Option<String>, ChainError> {
        let proxy = Handle::mihomo()
            .get_proxy_by_name(group_name)
            .await
            .map_err(|err| ChainError::MihomoGateway {
                operation: "get_proxy_by_name".to_owned(),
                detail: format!("{group_name}: {err}"),
            })?;
        Ok(proxy.now)
    }

    async fn fetch_exit_ip(&self, path_obj: &str, ip_echo_url: &str) -> Result<String, ChainError> {
        let _guard = self.probe_lock.lock().await;
        Handle::mihomo()
            .select_node_for_group("_co.probe_sel", path_obj)
            .await
            .map_err(|err| ChainError::IpProbe {
                detail: format!("failed to point _co.probe_sel at '{path_obj}': {err}"),
            })?;

        let proxy_url = format!("http://127.0.0.1:{}", self.probe_port);
        let proxy = reqwest::Proxy::all(&proxy_url).map_err(|err| ChainError::IpProbe {
            detail: format!("invalid loopback probe proxy '{proxy_url}': {err}"),
        })?;
        let client = reqwest::Client::builder()
            .proxy(proxy)
            .timeout(Duration::from_secs(IP_CHECK_TIMEOUT_SECS))
            .build()
            .map_err(|err| ChainError::IpProbe {
                detail: format!("failed to build probe HTTP client: {err}"),
            })?;

        let response = client
            .get(ip_echo_url)
            .send()
            .await
            .map_err(|err| ChainError::IpProbe {
                detail: format!("request to '{ip_echo_url}' via '{path_obj}' failed: {err}"),
            })?;
        if !response.status().is_success() {
            return Err(ChainError::IpProbe {
                detail: format!("IP echo endpoint returned HTTP {}", response.status()),
            });
        }
        let body = response.text().await.map_err(|err| ChainError::IpProbe {
            detail: format!("failed to read IP echo body: {err}"),
        })?;
        let ip_text = body.trim().to_owned();
        if ip_text.parse::<IpAddr>().is_err() {
            return Err(ChainError::IpProbe {
                detail: format!("IP echo endpoint returned non-IP payload: '{ip_text}'"),
            });
        }
        Ok(ip_text)
    }

    async fn measure_throughput(
        &self,
        path_obj: &str,
        url: &str,
        duration_ms: u64,
        max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        let _guard = self.probe_lock.lock().await;
        Handle::mihomo()
            .select_node_for_group("_co.probe_sel", path_obj)
            .await
            .map_err(|err| ChainError::IpProbe {
                detail: format!("failed to point _co.probe_sel at '{path_obj}': {err}"),
            })?;
        stream_throughput_sample(self.probe_port, path_obj, url, duration_ms, max_bytes).await
    }

    async fn is_network_online(&self) -> bool {
        has_active_network_interface()
    }

    async fn observe_path_traffic(&self, path_obj: &str) -> Option<PassivePathTraffic> {
        let connections = Handle::mihomo().get_connections().await.ok()?;
        let now = chrono::Utc::now();
        let mut stats = PassivePathTraffic::default();
        for conn in connections.connections.unwrap_or_default() {
            if !conn.chains.iter().any(|c| c == path_obj) {
                continue;
            }
            stats.active_connections = stats.active_connections.saturating_add(1);
            stats.total_download_bytes = stats.total_download_bytes.saturating_add(conn.download);
            stats.total_upload_bytes = stats.total_upload_bytes.saturating_add(conn.upload);
            let old_enough = chrono::DateTime::parse_from_rfc3339(&conn.start).is_ok_and(|started| {
                now.signed_duration_since(started.with_timezone(&chrono::Utc)) >= chrono::Duration::seconds(3)
            });
            if conn.upload > 0 && conn.download == 0 && old_enough {
                stats.stalled_connections = stats.stalled_connections.saturating_add(1);
            }
        }
        (stats.active_connections > 0).then_some(stats)
    }
}

pub(crate) fn has_active_network_interface() -> bool {
    let Ok(interfaces) = NetworkInterface::show() else {
        return true;
    };
    interfaces.into_iter().any(|iface| {
        iface.addr.into_iter().any(|addr| match addr {
            Addr::V4(v4) => !v4.ip.is_loopback() && !v4.ip.is_link_local() && !v4.ip.is_unspecified(),
            Addr::V6(v6) => !v6.ip.is_loopback() && !v6.ip.is_unicast_link_local() && !v6.ip.is_unspecified(),
        })
    })
}

pub(crate) async fn select_group_with_retry(group: &str, target: &str) -> std::result::Result<(), String> {
    let mihomo = Handle::mihomo();
    for attempt in 0..5 {
        match mihomo.select_node_for_group(group, target).await {
            Ok(()) => return Ok(()),
            Err(err) if attempt < 4 => {
                let _ = err;
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            Err(err) => return Err(err.to_string()),
        }
    }
    Ok(())
}

pub(crate) async fn sync_mihomo_desired_selections(
    desired: &[(String, String)],
    telemetry: &std::collections::HashMap<String, chain_outbound::ExitTelemetry>,
) {
    for (group, default_target) in desired {
        let target = group
            .strip_prefix("_co.")
            .and_then(|s| s.strip_suffix(".sel"))
            .and_then(|id| telemetry.get(id))
            .and_then(|t| t.active_path_obj.as_deref())
            .unwrap_or(default_target.as_str());
        if let Err(err) = select_group_with_retry(group, target).await {
            clash_verge_logging::logging!(
                warn,
                clash_verge_logging::Type::Core,
                "Failed to sync mihomo group {group} -> {target}: {err}"
            );
        }
    }
}

pub(crate) async fn persist_clash_mode_setting(mode_str: &str) {
    let mut mapping = Mapping::new();
    mapping.insert(Value::from("mode"), Value::from(mode_str));
    let clash = crate::config::Config::clash().await;
    clash.edit_draft(|d| d.patch_config(&mapping));
    clash.apply();
    if let Err(err) = clash.data_arc().save_config().await {
        clash_verge_logging::logging!(
            warn,
            clash_verge_logging::Type::Config,
            "Failed to persist clash mode: {err:#}"
        );
    }
}

pub(crate) fn allocate_probe_port() -> u16 {
    if let Ok(listener) = TcpListener::bind(("127.0.0.1", DEFAULT_PROBE_PORT)) {
        return listener.local_addr().map_or(DEFAULT_PROBE_PORT, |addr| addr.port());
    }
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map_or(DEFAULT_PROBE_PORT, |addr| addr.port())
}

pub(crate) fn workspace_path() -> Result<PathBuf> {
    Ok(dirs::app_home_dir()?.join(CHAIN_CONFIG_FILE))
}

pub(crate) async fn read_workspace_from_disk() -> Result<Option<ChainWorkspaceConfig>> {
    let path = workspace_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .await
        .with_context(|| format!("reading {}", path.display()))?;
    let (parsed, migrated) = chain_outbound::parse_workspace_yaml_with_migration(&raw)
        .with_context(|| format!("parsing {}", path.display()))?;
    if migrated {
        clash_verge_logging::logging!(
            info,
            clash_verge_logging::Type::Config,
            "Migrated legacy Mode 2B workspace config at {} to Mode 2A",
            path.display()
        );
        persist_workspace(&parsed).await?;
    }
    Ok(Some(parsed))
}

pub(crate) async fn persist_workspace(ws: &ChainWorkspaceConfig) -> Result<()> {
    let path = workspace_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let yaml = serde_yaml_ng::to_string(ws)?;
    fs::write(&path, yaml).await?;
    Ok(())
}

pub(crate) async fn load_asset_pool(profiles: &IProfiles) -> Result<AssetPool> {
    let profiles_dir = dirs::app_profiles_dir()?;
    let mut subscriptions = Vec::new();
    for item in profiles.items.iter().flatten() {
        let Some(itype) = item.itype.as_deref() else {
            continue;
        };
        if !matches!(itype, "remote" | "local") {
            continue;
        }
        let (Some(uid), Some(file)) = (item.uid.as_ref(), item.file.as_ref()) else {
            continue;
        };
        let label = item.name.as_deref().unwrap_or(uid.as_str()).to_owned();
        let path = profiles_dir.join(file.as_str());
        let Ok(raw) = fs::read_to_string(&path).await else {
            continue;
        };
        match serde_yaml_ng::from_str::<Mapping>(&raw) {
            Ok(mapping) => {
                subscriptions.push(SubscriptionAsset::from_mapping(uid.to_string(), label, &mapping));
            }
            Err(err) => {
                let mut asset = SubscriptionAsset::from_mapping(uid.to_string(), label, &Mapping::new());
                asset.warnings.push(format!("YAML parse error: {err}"));
                subscriptions.push(asset);
            }
        }
    }
    Ok(AssetPool::from_subscriptions(subscriptions))
}

pub(crate) fn overlay_compiled_mapping(base: &mut Mapping, compiled: &Mapping) {
    for key in ["mode", "proxies", "proxy-groups", "dns", "sniffer", "rules"] {
        if let Some(val) = compiled.get(key) {
            base.insert(Value::from(key), val.clone());
        }
    }
    for opt_key in ["proxy-providers", "rule-providers"] {
        if let Some(val) = compiled.get(opt_key) {
            base.insert(Value::from(opt_key), val.clone());
        } else {
            base.remove(opt_key);
        }
    }
    let mut listeners: Vec<Value> = base
        .get("listeners")
        .and_then(Value::as_sequence)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.get("name").and_then(Value::as_str) != Some("_co_probe_in"))
        .collect();
    if let Some(Value::Sequence(probe_listeners)) = compiled.get("listeners") {
        listeners.extend(probe_listeners.iter().cloned());
    }
    base.insert(Value::from("listeners"), Value::Sequence(listeners));
}
