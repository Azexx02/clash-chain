#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, OutboundTarget, ProbeSettings,
    RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::{ExitRuntimeState, FreezeReason};
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_workspace};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const SUB_YAML: &str = r#"
proxies:
  - { name: "r1", type: ss, server: relay1.example.com, port: 8381, cipher: aes-128-gcm, password: "p1" }
  - { name: "r2", type: ss, server: relay2.example.com, port: 8382, cipher: aes-128-gcm, password: "p2" }
  - { name: "US-Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct ReoptMockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    ip: Mutex<String>,
    selections: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl MihomoGateway for ReoptMockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        match self.delays.lock().await.get(obj_name) {
            Some(Ok(rtt)) => Ok(*rtt),
            _ => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: format!("timeout on {obj_name}"),
            }),
        }
    }

    async fn select_group_proxy(&self, group_name: &str, target_obj: &str) -> Result<(), ChainError> {
        self.selections
            .lock()
            .await
            .push((group_name.to_owned(), target_obj.to_owned()));
        Ok(())
    }

    async fn get_group_selected(&self, group_name: &str) -> Result<Option<String>, ChainError> {
        let list = self.selections.lock().await;
        Ok(list.iter().rev().find(|(g, _)| g == group_name).map(|(_, t)| t.clone()))
    }

    async fn fetch_exit_ip(&self, _path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        Ok(self.ip.lock().await.clone())
    }

    async fn measure_throughput(
        &self,
        _path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        Ok(ThroughputSample {
            bytes_transferred: 0,
            ttfb_ms: 5,
            elapsed_ms: 10,
            throughput_kbps: 1000,
        })
    }
}

struct MockClock(AtomicU64);

impl Clock for MockClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn reoptimize_respects_improvement_threshold_cooldown_and_ip_drift() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", SUB_YAML)]).unwrap();
    let s1 = pool.subscription("s1").unwrap();
    let r1 = s1.nodes[0].to_node_ref();
    let r2 = s1.nodes[1].to_node_ref();
    let exit_node = s1.nodes[2].to_node_ref();

    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_us".to_owned(),
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: vec![],
                    instance_id: None,
                }],
                max_hops: 1,
                ..RelayPoolConfig::default()
            },
            ..ChainExitConfig::default()
        }],
        ..ChainWorkspaceConfig::default()
    };
    let compilation = compile_workspace(&ws, &pool, 17899).unwrap();
    let paths = &compilation.compiled_exits["exit_us"].paths;
    let p_r1 = paths
        .iter()
        .find(|p| p.hops == std::slice::from_ref(&r1))
        .unwrap()
        .obj_name
        .clone();
    let p_r2 = paths
        .iter()
        .find(|p| p.hops == std::slice::from_ref(&r2))
        .unwrap()
        .obj_name
        .clone();

    let gw = Arc::new(ReoptMockGateway::default());
    *gw.ip.lock().await = "80.174.176.197".to_owned();
    let clock = Arc::new(MockClock(AtomicU64::new(10_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compilation, ProbeSettings::default()).await;

    // Seed baseline IP via initial guard verification so IP drift guard is armed.
    {
        let mut d = gw.delays.lock().await;
        d.insert(p_r1.clone(), Ok(100));
        d.insert(p_r2.clone(), Ok(90));
    }
    assert!(
        !engine
            .reoptimize_exit_rtt("exit_us", &CancellationToken::new())
            .await
            .unwrap()
    );
    let snap = engine.snapshot_telemetry().await;
    assert_eq!(snap["exit_us"].active_hops, vec!["r1".to_owned()]);
    assert_eq!(snap["exit_us"].last_rtt_ms, Some(100));

    // Significant gain (180ms -> 50ms) triggers switch and arms 900s cooldown.
    {
        let mut d = gw.delays.lock().await;
        d.insert(p_r1.clone(), Ok(180));
        d.insert(p_r2.clone(), Ok(50));
    }
    assert!(
        engine
            .reoptimize_exit_rtt("exit_us", &CancellationToken::new())
            .await
            .unwrap()
    );
    let snap = engine.snapshot_telemetry().await;
    assert_eq!(snap["exit_us"].active_hops, vec!["r2".to_owned()]);
    assert_eq!(snap["exit_us"].last_rtt_ms, Some(50));

    // Cooldown prevents immediate flip back even if r1 suddenly becomes faster.
    {
        let mut d = gw.delays.lock().await;
        d.insert(p_r1.clone(), Ok(20));
        d.insert(p_r2.clone(), Ok(200));
    }
    assert!(
        !engine
            .reoptimize_exit_rtt("exit_us", &CancellationToken::new())
            .await
            .unwrap()
    );

    // Advance past cooldown and verify IP drift freezes rather than switching.
    engine.verify_exit_ip("exit_us").await.unwrap();
    clock.0.store(11_000, Ordering::Relaxed);
    *gw.ip.lock().await = "1.2.3.4".to_owned();
    assert!(
        !engine
            .reoptimize_exit_rtt("exit_us", &CancellationToken::new())
            .await
            .unwrap()
    );
    let frozen_snap = engine.snapshot_telemetry().await;
    assert!(matches!(
        frozen_snap["exit_us"].state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. }
        }
    ));
}
