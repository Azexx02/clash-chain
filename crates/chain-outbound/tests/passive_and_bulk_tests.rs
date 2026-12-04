#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::gateway::PassivePathTraffic;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, GraphEndpoint, ManualEdgePriority,
    ManualGraphEdge, ManualRouteConfig, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode,
};
use chain_outbound::telemetry::{ExitRuntimeState, PathOrigin};
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_workspace};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const BULK_SUB_YAML: &str = r#"
proxies:
  - { name: "N0", type: ss, server: n0.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N1", type: ss, server: n1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N2", type: ss, server: n2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N3", type: ss, server: n3.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N4", type: ss, server: n4.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N5", type: ss, server: n5.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N6", type: ss, server: n6.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N7", type: ss, server: n7.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N8", type: ss, server: n8.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "N9", type: ss, server: n9.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p" }
  - { name: "Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct MockGw {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    tps: Mutex<HashMap<String, Result<ThroughputSample, String>>>,
    ips: Mutex<HashMap<String, String>>,
    passive: Mutex<Option<PassivePathTraffic>>,
    delay_calls: AtomicU64,
}

#[async_trait]
impl MihomoGateway for MockGw {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.delay_calls.fetch_add(1, Ordering::Relaxed);
        match self.delays.lock().await.get(obj_name) {
            Some(Ok(rtt)) => Ok(*rtt),
            _ => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: format!("timeout for {obj_name}"),
            }),
        }
    }

    async fn select_group_proxy(&self, _group: &str, _target: &str) -> Result<(), ChainError> {
        Ok(())
    }

    async fn get_group_selected(&self, _group: &str) -> Result<Option<String>, ChainError> {
        Ok(None)
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _url: &str) -> Result<String, ChainError> {
        self.ips
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: "no ip".to_owned(),
            })
    }

    async fn measure_throughput(
        &self,
        path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        match self.tps.lock().await.get(path_obj) {
            Some(Ok(sample)) => Ok(sample.clone()),
            _ => Err(ChainError::IpProbe {
                detail: "tp timeout".to_owned(),
            }),
        }
    }

    async fn observe_path_traffic(&self, _path_obj: &str) -> Option<PassivePathTraffic> {
        self.passive.lock().await.clone()
    }
}

struct StubClock(AtomicU64);
impl Clock for StubClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn bulk_timeout_requires_strictly_over_80_percent_across_full_subscription() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", BULK_SUB_YAML)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    let n0 = sub.nodes[0].to_node_ref();
    let n1 = sub.nodes[1].to_node_ref();
    let exit_node = sub.nodes[10].to_node_ref();
    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_b".to_owned(),
            },
            ..Default::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_b".to_owned(),
            display_name: "B".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: Vec::new(),
                    instance_id: None,
                }],
                max_hops: 1,
                max_per_entry: 1,
                ..Default::default()
            },
            manual_route: ManualRouteConfig {
                edges: vec![
                    ManualGraphEdge {
                        id: "e1".to_owned(),
                        from: GraphEndpoint::Local,
                        to: GraphEndpoint::Node { node: n0 },
                        source_handle: None,
                        target_handle: None,
                        priority: ManualEdgePriority::Backup,
                    },
                    ManualGraphEdge {
                        id: "e2".to_owned(),
                        from: GraphEndpoint::Local,
                        to: GraphEndpoint::Node { node: n1 },
                        source_handle: None,
                        target_handle: None,
                        priority: ManualEdgePriority::Backup,
                    },
                ],
                strict_manual_only: true,
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();

    // 8/10 nodes timeout (exactly 80%, NOT > 80%), N8 & N9 succeed -> failures ARE recorded.
    let gw = Arc::new(MockGw::default());
    gw.delays.lock().await.insert("DIRECT".to_owned(), Ok(20));
    gw.delays.lock().await.insert("s1::N8".to_owned(), Ok(45));
    gw.delays.lock().await.insert("s1::N9".to_owned(), Ok(45));
    let clock = Arc::new(StubClock(AtomicU64::new(1_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine.rank_tick_exit("exit_b").await.unwrap();
    assert!(!engine.export_history_store().await.envs.is_empty());

    // Now 9/10 nodes timeout (90% > 80%) -> bulk failure excluded from fresh HistoryStore.
    let gw2 = Arc::new(MockGw::default());
    gw2.delays.lock().await.insert("DIRECT".to_owned(), Ok(20));
    gw2.delays.lock().await.insert("s1::N9".to_owned(), Ok(45));
    let engine2 = ExitGuardEngine::new(
        Arc::clone(&gw2),
        Arc::new(StubClock(AtomicU64::new(1_000))),
        ProbeSettings::default(),
    );
    engine2.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine2.rank_tick_exit("exit_b").await.unwrap();
    assert!(engine2.export_history_store().await.envs.is_empty());
}

#[tokio::test]
async fn reoptimize_returns_to_linked_package_node_over_unlinked_auto_and_passive_liveness_skips_probe() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", BULK_SUB_YAML)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    let linked1 = sub.nodes[0].to_node_ref();
    let unlinked2 = sub.nodes[1].to_node_ref();
    let exit_node = sub.nodes[10].to_node_ref();
    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_p".to_owned(),
            },
            ..Default::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_p".to_owned(),
            display_name: "P".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![
                    RelaySourceItem::Node { node: linked1.clone() },
                    RelaySourceItem::Node { node: unlinked2 },
                ],
                max_hops: 1,
                ..Default::default()
            },
            manual_route: ManualRouteConfig {
                edges: vec![ManualGraphEdge {
                    id: "e1".to_owned(),
                    from: GraphEndpoint::Local,
                    to: GraphEndpoint::Node { node: linked1 },
                    source_handle: None,
                    target_handle: None,
                    priority: ManualEdgePriority::Backup,
                }],
                strict_manual_only: false,
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_p"];
    let manual_path = info
        .paths
        .iter()
        .find(|p| p.origin == PathOrigin::ManualBackup)
        .unwrap()
        .clone();
    let auto_path = info
        .paths
        .iter()
        .find(|p| p.origin == PathOrigin::Auto1Hop)
        .unwrap()
        .clone();

    let gw = Arc::new(MockGw::default());
    // Initially only unlinked auto path responds -> initial probe falls back to Auto1Hop.
    gw.delays.lock().await.insert(auto_path.obj_name.clone(), Ok(40));
    gw.ips
        .lock()
        .await
        .insert(auto_path.obj_name.clone(), "80.174.176.197".to_owned());
    gw.ips
        .lock()
        .await
        .insert(manual_path.obj_name.clone(), "80.174.176.197".to_owned());

    let clock = Arc::new(StubClock(AtomicU64::new(1_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine.probe_board_exits_initial(CancellationToken::new()).await;
    assert_eq!(
        engine.snapshot_telemetry().await["exit_p"].active_path_id.as_deref(),
        Some(auto_path.path_id.as_str())
    );

    // Tick 1 pins baseline IP + last_active_rtt_ts and seeds passive baseline.
    gw.passive.lock().await.replace(PassivePathTraffic {
        active_connections: 1,
        total_download_bytes: 100_000,
        total_upload_bytes: 10_000,
        stalled_connections: 0,
    });
    let calls_before = gw.delay_calls.load(Ordering::Relaxed);
    engine.tick_exit("exit_p").await.unwrap();
    let calls_after_tick1 = gw.delay_calls.load(Ordering::Relaxed);
    assert_eq!(calls_after_tick1, calls_before + 2);

    // Tick 2 with growing download and 0 stalls skips delay_proxy and computes passive Kbps.
    clock.0.store(1_010, Ordering::Relaxed);
    gw.passive.lock().await.replace(PassivePathTraffic {
        active_connections: 1,
        total_download_bytes: 600_000,
        total_upload_bytes: 20_000,
        stalled_connections: 0,
    });
    engine.tick_exit("exit_p").await.unwrap();
    assert_eq!(gw.delay_calls.load(Ordering::Relaxed), calls_after_tick1);
    assert!(
        engine.snapshot_telemetry().await["exit_p"]
            .last_throughput_kbps
            .unwrap_or(0)
            > 0
    );

    // Tick 3 with stalled connection immediately falls back to active delay_proxy.
    clock.0.store(1_020, Ordering::Relaxed);
    gw.passive.lock().await.replace(PassivePathTraffic {
        active_connections: 1,
        total_download_bytes: 600_000,
        total_upload_bytes: 25_000,
        stalled_connections: 1,
    });
    engine.tick_exit("exit_p").await.unwrap();
    assert_eq!(gw.delay_calls.load(Ordering::Relaxed), calls_after_tick1 + 1);

    // Advance past breaker backoff; linked package node recovers (even slower at 65ms than unlinked 40ms) -> reoptimize switches back to ManualBackup.
    clock.0.store(1_400, Ordering::Relaxed);
    gw.delays.lock().await.insert(manual_path.obj_name.clone(), Ok(65));
    let switched = engine
        .reoptimize_exit_rtt("exit_p", &CancellationToken::new())
        .await
        .unwrap();
    assert!(switched);
    let snap = engine.snapshot_telemetry().await;
    assert_eq!(
        snap["exit_p"].active_path_id.as_deref(),
        Some(manual_path.path_id.as_str())
    );
    assert!(matches!(
        snap["exit_p"].state,
        ExitRuntimeState::ManualRunning { degraded: false, .. }
    ));
}
