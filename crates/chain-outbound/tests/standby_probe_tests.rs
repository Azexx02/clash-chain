#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, ManualRouteConfig,
    OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::ExitRuntimeState;
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_mode_2a};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;

const SUB_A_YAML: &str = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
"#;

const SUB_B_YAML: &str = r#"
proxies:
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
  - { name: "JP-Static", type: socks5, server: 80.174.176.198, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct MockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    selections: Mutex<Vec<(String, String)>>,
    throughput_calls: AtomicU64,
}

#[async_trait]
impl MihomoGateway for MockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        match self.delays.lock().await.get(obj_name) {
            Some(Ok(rtt)) => Ok(*rtt),
            _ => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: format!("failed: {obj_name}"),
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

    async fn get_group_selected(&self, _group_name: &str) -> Result<Option<String>, ChainError> {
        Ok(None)
    }

    async fn fetch_exit_ip(&self, _path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        Ok("80.174.176.198".to_owned())
    }

    async fn measure_throughput(
        &self,
        _path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        self.throughput_calls.fetch_add(1, Ordering::Relaxed);
        Ok(ThroughputSample {
            ttfb_ms: 50,
            throughput_kbps: 10_000,
            bytes_transferred: 1024,
            elapsed_ms: 100,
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
async fn inspected_exit_promotes_to_active_and_standby_recovers_without_speedtest() {
    let pool = AssetPool::from_raw_yaml([("subA", "A", SUB_A_YAML), ("subB", "B", SUB_B_YAML)]).unwrap();
    let us_node = pool.subscription("subB").unwrap().nodes[0].to_node_ref();
    let jp_node = pool.subscription("subB").unwrap().nodes[1].to_node_ref();

    let relay_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Unified,
        tier1_sources: vec![RelaySourceItem::Subscription {
            source_id: "subA".to_owned(),
            label: "A".to_owned(),
            exclude: Vec::new(),
            instance_id: None,
        }],
        tier2_sources: Vec::new(),
        exclude: Vec::new(),
        max_per_entry: 2,
        max_hops: 2,
        auto_max_hops: 2,
    };

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![
            ChainExitConfig {
                id: "ex_active".to_owned(),
                display_name: "US".to_owned(),
                exit_node: us_node,
                board_id: "default".to_owned(),
                direct_to_exit: DirectToExitPolicy::Candidate,
                paused: false,
                relay_pool: relay_pool.clone(),
                manual_route: ManualRouteConfig::default(),
            },
            ChainExitConfig {
                id: "ex_standby".to_owned(),
                display_name: "JP".to_owned(),
                exit_node: jp_node,
                board_id: "default".to_owned(),
                direct_to_exit: DirectToExitPolicy::Candidate,
                paused: false,
                relay_pool,
                manual_route: ManualRouteConfig::default(),
            },
        ],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "ex_active".to_owned(),
            },
            layer2_engine: Layer2Engine::default(),
            ..ClientRoutingConfig::default()
        },
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_mode_2a(&ws, &pool, 17899).unwrap();
    let standby_info = compiled.compiled_exits.get("ex_standby").unwrap();
    let standby_first = standby_info.paths[0].obj_name.clone();
    let standby_second = standby_info.paths[1].obj_name.clone();

    let gw = Arc::new(MockGateway::default());
    gw.delays.lock().await.insert(standby_second.clone(), Ok(45));
    let clock = Arc::new(MockClock(AtomicU64::new(1_700_000_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    // Standby exit is not in active_exit_ids initially.
    assert!(!engine.active_exit_ids_snapshot().await.contains("ex_standby"));

    // First path fails on standby -> tick_standby_exit switches to healthy backup path and keeps Dormant.
    engine.tick_standby_exit("ex_standby").await.unwrap();
    let tel = engine.snapshot_telemetry().await;
    let st = tel.get("ex_standby").unwrap();
    assert!(matches!(st.state, ExitRuntimeState::Dormant));
    assert_eq!(st.active_path_obj.as_deref(), Some(standby_second.as_str()));
    assert_eq!(gw.throughput_calls.load(Ordering::Relaxed), 0);

    // Calling again within 600s is throttled even if standby_second is removed.
    gw.delays.lock().await.remove(&standby_second);
    gw.delays.lock().await.insert(standby_first.clone(), Ok(40));
    clock.0.fetch_add(120, Ordering::Relaxed);
    engine.tick_standby_exit("ex_standby").await.unwrap();
    assert_eq!(
        engine
            .snapshot_telemetry()
            .await
            .get("ex_standby")
            .unwrap()
            .active_path_obj
            .as_deref(),
        Some(standby_second.as_str())
    );

    // Inspecting ex_standby in workbench promotes it to active; clearing demotes back to Dormant.
    engine.set_inspected_exit_id(Some("ex_standby".to_owned())).await;
    assert!(engine.active_exit_ids_snapshot().await.contains("ex_standby"));
    assert!(matches!(
        engine.snapshot_telemetry().await.get("ex_standby").unwrap().state,
        ExitRuntimeState::ColdStart
    ));

    engine.set_inspected_exit_id(None).await;
    assert!(!engine.active_exit_ids_snapshot().await.contains("ex_standby"));
    assert!(matches!(
        engine.snapshot_telemetry().await.get("ex_standby").unwrap().state,
        ExitRuntimeState::Dormant
    ));
}
