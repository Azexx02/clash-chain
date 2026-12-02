use crate::core::chain_gateway::{TauriMihomoGateway, read_workspace_from_disk};
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{
    ChainError, CustomProxyGroup, ExitGuardEngine, ExitIpCheckResult, ManualScanReport, ProbeSettings, SystemClock,
    ThroughputSample,
};
use clash_verge_logging::{Type, logging};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;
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

    pub async fn verify_exit_ip(&self, exit_id: &str) -> anyhow::Result<ExitIpCheckResult> {
        Ok(self.guard.verify_exit_ip(exit_id).await?)
    }
}

pub(crate) async fn stream_throughput_sample(
    probe_port: u16,
    path_obj: &str,
    url: &str,
    duration_ms: u64,
    max_bytes: usize,
) -> Result<ThroughputSample, ChainError> {
    let proxy_url = format!("http://127.0.0.1:{probe_port}");
    let proxy = reqwest::Proxy::all(&proxy_url).map_err(|err| ChainError::IpProbe {
        detail: format!("invalid loopback probe proxy '{proxy_url}': {err}"),
    })?;
    let total_timeout = Duration::from_millis(duration_ms.saturating_add(5_000));
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(total_timeout)
        .build()
        .map_err(|err| ChainError::IpProbe {
            detail: format!("failed to build throughput probe client: {err}"),
        })?;

    let req_start = Instant::now();
    let mut response = client.get(url).send().await.map_err(|err| ChainError::IpProbe {
        detail: format!("throughput request via '{path_obj}' failed: {err}"),
    })?;
    if !response.status().is_success() {
        return Err(ChainError::IpProbe {
            detail: format!("throughput probe returned HTTP {}", response.status()),
        });
    }

    let window = Duration::from_millis(duration_ms.max(200));
    let mut first_chunk_at: Option<Instant> = None;
    let mut bytes_transferred = 0u64;

    while let Some(chunk) = response.chunk().await.map_err(|err| ChainError::IpProbe {
        detail: format!("reading throughput stream failed: {err}"),
    })? {
        if chunk.is_empty() {
            continue;
        }
        let body_start = *first_chunk_at.get_or_insert_with(Instant::now);
        bytes_transferred = bytes_transferred.saturating_add(chunk.len() as u64);
        if bytes_transferred >= max_bytes as u64 || body_start.elapsed() >= window {
            break;
        }
    }

    let ttfb_ms = first_chunk_at.map_or_else(
        || u32::try_from(req_start.elapsed().as_millis()).unwrap_or(u32::MAX),
        |ts| u32::try_from(ts.duration_since(req_start).as_millis()).unwrap_or(u32::MAX),
    );
    let transfer_ms_u128 = first_chunk_at.map_or(1, |ts| ts.elapsed().as_millis().max(1));
    let kbps_u128 = u128::from(bytes_transferred).saturating_mul(8) / transfer_ms_u128;

    Ok(ThroughputSample {
        ttfb_ms,
        throughput_kbps: u32::try_from(kbps_u128).unwrap_or(u32::MAX),
        bytes_transferred,
        elapsed_ms: u32::try_from(req_start.elapsed().as_millis()).unwrap_or(u32::MAX),
    })
}
