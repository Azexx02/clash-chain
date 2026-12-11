use crate::core::handle::Handle;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri_plugin_mihomo::models::WsConnectionId;
use tokio::sync::{Mutex, Notify};

const STREAM_STALE_MS: u64 = 5_000;
const FIRST_SAMPLE_WAIT_MS: u64 = 1_200;
const WS_CLOSE_NORMAL: u64 = 1_000;

#[derive(serde::Deserialize)]
struct MemoryPayload {
    inuse: u64,
}

static LAST_MEMORY_BYTES: AtomicU64 = AtomicU64::new(0);
static LAST_SAMPLE_MS: AtomicU64 = AtomicU64::new(0);
static WS_CONN: LazyLock<Mutex<Option<WsConnectionId>>> = LazyLock::new(|| Mutex::new(None));
static MEMORY_NOTIFY: LazyLock<Notify> = LazyLock::new(Notify::new);

fn epoch_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX)
}

fn record_sample(bytes: u64) {
    LAST_MEMORY_BYTES.store(bytes, Ordering::Release);
    LAST_SAMPLE_MS.store(epoch_ms(), Ordering::Release);
    MEMORY_NOTIFY.notify_waiters();
}

pub(super) async fn read_core_memory_bytes(fallback: u64) -> u64 {
    if fallback > 0 {
        record_sample(fallback);
        return fallback;
    }

    let mut guard = WS_CONN.lock().await;
    let is_fresh =
        guard.is_some() && epoch_ms().saturating_sub(LAST_SAMPLE_MS.load(Ordering::Acquire)) < STREAM_STALE_MS;
    if is_fresh {
        return LAST_MEMORY_BYTES.load(Ordering::Acquire);
    }

    if let Some(old_id) = guard.take() {
        let _ = Handle::mihomo().disconnect(old_id, Some(WS_CLOSE_NORMAL)).await;
    }

    let notified = MEMORY_NOTIFY.notified();
    let Ok(conn_id) = Handle::mihomo()
        .ws_memory(|raw| {
            if let Ok(payload) = serde_json::from_slice::<MemoryPayload>(&raw) {
                record_sample(payload.inuse);
            }
        })
        .await
    else {
        return LAST_MEMORY_BYTES.load(Ordering::Acquire);
    };
    *guard = Some(conn_id);
    drop(guard);

    if LAST_MEMORY_BYTES.load(Ordering::Acquire) == 0 {
        let _ = tokio::time::timeout(Duration::from_millis(FIRST_SAMPLE_WAIT_MS), notified).await;
    }
    LAST_MEMORY_BYTES.load(Ordering::Acquire)
}

pub(super) async fn reset_core_memory_stream() {
    let old_id = WS_CONN.lock().await.take();
    if let Some(id) = old_id {
        let _ = Handle::mihomo().disconnect(id, Some(WS_CLOSE_NORMAL)).await;
    }
    LAST_MEMORY_BYTES.store(0, Ordering::Release);
    LAST_SAMPLE_MS.store(0, Ordering::Release);
}
