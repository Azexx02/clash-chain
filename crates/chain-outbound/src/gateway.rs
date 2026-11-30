use crate::error::ChainError;
use crate::scan_types::ThroughputSample;
use async_trait::async_trait;
use std::time::{SystemTime, UNIX_EPOCH};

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
}

pub trait Clock: Send + Sync {
    fn now_unix_secs(&self) -> u64;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_secs(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }
}
