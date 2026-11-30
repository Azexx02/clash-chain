use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{ChainError, ManualScanReport, PrimaryGroupView, ThroughputSample};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(crate) struct ScanRegistry {
    active: Mutex<HashMap<String, CancellationToken>>,
}

impl ScanRegistry {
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
    pub async fn scan_exit(&self, exit_id: &str) -> anyhow::Result<ManualScanReport> {
        let token = self.scans.begin(exit_id).await;
        let result = self.guard.scan_exit(exit_id, token).await;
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

    pub async fn primary_groups(&self) -> anyhow::Result<Vec<PrimaryGroupView>> {
        let group_names = self
            .last_compilation
            .read()
            .await
            .as_ref()
            .map_or_default(|c| c.primary_select_groups.clone());
        list_primary_groups(&group_names).await
    }

    pub async fn select_primary_group_node(&self, group_name: &str, proxy_name: &str) -> anyhow::Result<()> {
        select_primary_group(group_name, proxy_name).await?;
        Handle::notify_chain_state_changed();
        Ok(())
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

pub(crate) async fn list_primary_groups(group_names: &[String]) -> Result<Vec<PrimaryGroupView>, anyhow::Error> {
    let mihomo = Handle::mihomo();
    let mut out = Vec::with_capacity(group_names.len());
    for name in group_names {
        if let Ok(proxy) = mihomo.get_proxy_by_name(name).await {
            out.push(PrimaryGroupView {
                name: name.clone(),
                group_type: proxy.proxy_type.as_str().to_owned(),
                now: proxy.now,
                all: proxy.all.unwrap_or_default(),
            });
        }
    }
    Ok(out)
}

pub(crate) async fn select_primary_group(group_name: &str, proxy_name: &str) -> Result<(), anyhow::Error> {
    Handle::mihomo()
        .select_node_for_group(group_name, proxy_name)
        .await
        .map_err(|err| anyhow::anyhow!("selecting '{proxy_name}' on primary group '{group_name}': {err}"))
}
