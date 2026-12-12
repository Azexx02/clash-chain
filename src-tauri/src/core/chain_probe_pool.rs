use crate::core::handle::Handle;
use chain_outbound::{ChainError, ThroughputSample};
use std::collections::HashSet;
use std::net::{IpAddr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

pub(crate) const PROBE_SLOT_COUNT: usize = 4;
const DEFAULT_PROBE_PORT: u16 = 17899;
const IP_CHECK_TIMEOUT_MS: u64 = 3_500;
const EARLY_CUTOFF_POST_TTFB_MS: u128 = 400;
const EARLY_CUTOFF_PCT: u128 = 35;

pub(crate) fn allocate_probe_ports(count: usize) -> Vec<u16> {
    let mut listeners = Vec::with_capacity(count);
    let mut seen = HashSet::with_capacity(count);
    for idx in 0..count {
        let preferred = DEFAULT_PROBE_PORT.saturating_add(u16::try_from(idx).unwrap_or(0));
        let bound = TcpListener::bind(("127.0.0.1", preferred))
            .ok()
            .filter(|l| l.local_addr().is_ok_and(|a| !seen.contains(&a.port())))
            .or_else(|| TcpListener::bind(("127.0.0.1", 0)).ok());
        if let Some(listener) = bound
            && let Ok(addr) = listener.local_addr()
            && seen.insert(addr.port())
        {
            listeners.push(listener);
            continue;
        }
        seen.insert(preferred);
    }
    let mut ports: Vec<u16> = listeners
        .iter()
        .filter_map(|l| l.local_addr().ok().map(|a| a.port()))
        .collect();
    drop(listeners);
    while ports.len() < count {
        let next = DEFAULT_PROBE_PORT.saturating_add(u16::try_from(ports.len()).unwrap_or(0));
        ports.push(next);
    }
    ports
}

struct ProbeSlot {
    selector: String,
    port: u16,
    ip_client: reqwest::Client,
}

pub(crate) struct ProbeSlotPool {
    slots: Vec<ProbeSlot>,
    slot_sem: Arc<Semaphore>,
    bulk_sem: Arc<Semaphore>,
    free_slots: Arc<std::sync::Mutex<Vec<usize>>>,
}

struct SlotLease {
    idx: usize,
    free_slots: Arc<std::sync::Mutex<Vec<usize>>>,
    _slot_permit: OwnedSemaphorePermit,
    _bulk_permit: Option<OwnedSemaphorePermit>,
}

impl Drop for SlotLease {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.free_slots.lock() {
            guard.push(self.idx);
        }
    }
}

impl ProbeSlotPool {
    pub(crate) fn new(ports: &[u16]) -> Self {
        let effective_ports = if ports.is_empty() {
            vec![DEFAULT_PROBE_PORT]
        } else {
            ports.to_vec()
        };
        let mut slots = Vec::with_capacity(effective_ports.len());
        for (idx, &port) in effective_ports.iter().enumerate() {
            let selector = if idx == 0 {
                "_co.probe_sel".to_owned()
            } else {
                format!("_co.probe_sel_{idx}")
            };
            let ip_client = build_slot_client(port, Duration::from_millis(IP_CHECK_TIMEOUT_MS));
            slots.push(ProbeSlot {
                selector,
                port,
                ip_client,
            });
        }
        let n = slots.len();
        let bulk_permits = n.saturating_sub(1).clamp(1, 3);
        let free: Vec<usize> = (0..n).rev().collect();
        Self {
            slots,
            slot_sem: Arc::new(Semaphore::new(n)),
            bulk_sem: Arc::new(Semaphore::new(bulk_permits)),
            free_slots: Arc::new(std::sync::Mutex::new(free)),
        }
    }

    async fn acquire_slot(&self, is_bulk: bool) -> Result<SlotLease, ChainError> {
        let bulk_permit = if is_bulk {
            Some(
                Arc::clone(&self.bulk_sem)
                    .acquire_owned()
                    .await
                    .map_err(|err| ChainError::IpProbe {
                        detail: format!("probe bulk semaphore closed: {err}"),
                    })?,
            )
        } else {
            None
        };
        let slot_permit = Arc::clone(&self.slot_sem)
            .acquire_owned()
            .await
            .map_err(|err| ChainError::IpProbe {
                detail: format!("probe slot semaphore closed: {err}"),
            })?;
        let idx = self.free_slots.lock().ok().and_then(|mut g| g.pop()).unwrap_or(0);
        Ok(SlotLease {
            idx,
            free_slots: Arc::clone(&self.free_slots),
            _slot_permit: slot_permit,
            _bulk_permit: bulk_permit,
        })
    }

    pub(crate) async fn fetch_exit_ip(&self, path_obj: &str, ip_echo_url: &str) -> Result<String, ChainError> {
        let lease = self.acquire_slot(false).await?;
        let slot = &self.slots[lease.idx];
        Handle::mihomo()
            .select_node_for_group(&slot.selector, path_obj)
            .await
            .map_err(|err| ChainError::IpProbe {
                detail: format!("failed to point {} at '{path_obj}': {err}", slot.selector),
            })?;

        let response = slot
            .ip_client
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
        drop(lease);
        let ip_text = body.trim().to_owned();
        if ip_text.parse::<IpAddr>().is_err() {
            return Err(ChainError::IpProbe {
                detail: format!("IP echo endpoint returned non-IP payload: '{ip_text}'"),
            });
        }
        Ok(ip_text)
    }

    pub(crate) async fn measure_throughput_guided(
        &self,
        path_obj: &str,
        url: &str,
        duration_ms: u64,
        max_bytes: usize,
        leader_kbps: Arc<AtomicU32>,
    ) -> Result<ThroughputSample, ChainError> {
        let lease = self.acquire_slot(true).await?;
        let slot = &self.slots[lease.idx];
        Handle::mihomo()
            .select_node_for_group(&slot.selector, path_obj)
            .await
            .map_err(|err| ChainError::IpProbe {
                detail: format!("failed to point {} at '{path_obj}': {err}", slot.selector),
            })?;

        let total_timeout = Duration::from_millis(duration_ms.saturating_add(4_000));
        let client = build_slot_client(slot.port, total_timeout);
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
            let elapsed_body_ms = body_start.elapsed().as_millis();
            if bytes_transferred >= max_bytes as u64 || body_start.elapsed() >= window {
                break;
            }
            let leader = u128::from(leader_kbps.load(Ordering::Relaxed));
            if leader > 0 && elapsed_body_ms >= EARLY_CUTOFF_POST_TTFB_MS {
                let cur_kbps = u128::from(bytes_transferred).saturating_mul(8) / elapsed_body_ms.max(1);
                if cur_kbps.saturating_mul(100) < leader.saturating_mul(EARLY_CUTOFF_PCT) {
                    break;
                }
            }
        }

        let ttfb_ms = first_chunk_at.map_or_else(
            || u32::try_from(req_start.elapsed().as_millis()).unwrap_or(u32::MAX),
            |ts| u32::try_from(ts.duration_since(req_start).as_millis()).unwrap_or(u32::MAX),
        );
        let transfer_ms_u128 = first_chunk_at.map_or(1, |ts| ts.elapsed().as_millis().max(1));
        let final_kbps =
            u32::try_from(u128::from(bytes_transferred).saturating_mul(8) / transfer_ms_u128).unwrap_or(u32::MAX);
        leader_kbps.fetch_max(final_kbps, Ordering::Relaxed);
        drop(lease);

        Ok(ThroughputSample {
            ttfb_ms,
            throughput_kbps: final_kbps,
            bytes_transferred,
            elapsed_ms: u32::try_from(req_start.elapsed().as_millis()).unwrap_or(u32::MAX),
        })
    }
}

fn build_slot_client(port: u16, timeout: Duration) -> reqwest::Client {
    let proxy_url = format!("http://127.0.0.1:{port}");
    let builder = reqwest::Client::builder().pool_max_idle_per_host(0).timeout(timeout);
    let builder = match reqwest::Proxy::all(&proxy_url) {
        Ok(proxy) => builder.proxy(proxy),
        Err(_) => builder,
    };
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}
