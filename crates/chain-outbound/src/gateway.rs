use crate::error::ChainError;
use crate::scan_types::ThroughputSample;
use async_trait::async_trait;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassivePathTraffic {
    pub active_connections: u32,
    pub total_download_bytes: u64,
    pub total_upload_bytes: u64,
    pub stalled_connections: u32,
}

#[async_trait]
pub trait MihomoGateway: Send + Sync {
    async fn delay_proxy(&self, obj_name: &str, url: &str, timeout_ms: u32) -> Result<u32, ChainError>;
    async fn select_group_proxy(&self, group_name: &str, target_obj: &str) -> Result<(), ChainError>;
    async fn get_group_selected(&self, group_name: &str) -> Result<Option<String>, ChainError>;
    async fn fetch_exit_ip(&self, path_obj: &str, ip_echo_url: &str) -> Result<String, ChainError>;
    async fn measure_throughput(
        &self,
        path_obj: &str,
        url: &str,
        duration_ms: u64,
        max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError>;

    async fn measure_throughput_guided(
        &self,
        path_obj: &str,
        url: &str,
        duration_ms: u64,
        max_bytes: usize,
        _leader_kbps: Arc<AtomicU32>,
    ) -> Result<ThroughputSample, ChainError> {
        self.measure_throughput(path_obj, url, duration_ms, max_bytes).await
    }

    async fn is_network_online(&self) -> bool {
        true
    }

    async fn observe_path_traffic(&self, _path_obj: &str) -> Option<PassivePathTraffic> {
        None
    }
}

pub trait Clock: Send + Sync {
    fn now_unix_secs(&self) -> u64;

    fn local_hour(&self) -> u8 {
        u8::try_from((self.now_unix_secs() / 3600) % 24).unwrap_or(0)
    }

    fn utc_offset_secs(&self) -> i32 {
        0
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_secs(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }

    fn local_hour(&self) -> u8 {
        use chrono::Timelike as _;
        u8::try_from(chrono::Local::now().hour()).unwrap_or(0)
    }

    fn utc_offset_secs(&self) -> i32 {
        chrono::Local::now().offset().local_minus_utc()
    }
}
