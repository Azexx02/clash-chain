#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, GraphEndpoint, ManualEdgePriority,
    ManualGraphEdge, ManualRouteConfig, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode,
    RoutingMode,
};
use chain_outbound::telemetry::{ExitRuntimeState, PathOrigin};
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_workspace};
use serde_yaml_ng::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const TEST_YAML: &str = r#"
proxies:
  - { name: "R1", type: ss, server: r1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "R2", type: ss, server: r2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "R3", type: ss, server: r3.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
  - { name: "R4", type: ss, server: r4.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p4" }
  - { name: "Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct StubGw {
    online: AtomicBool,
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    tps: Mutex<HashMap<String, Result<ThroughputSample, String>>>,
    ips: Mutex<HashMap<String, String>>,
    selected: Mutex<Vec<(String, String)>>,
}

impl StubGw {
    fn online() -> Self {
        Self {
            online: AtomicBool::new(true),
            ..Self::default()
        }
    }
}

#[async_trait]
impl MihomoGateway for StubGw {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        match self.delays.lock().await.get(obj_name) {
            Some(Ok(rtt)) => Ok(*rtt),
            _ => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: format!("timeout for {obj_name}"),
            }),
        }
    }

    async fn select_group_proxy(&self, group_name: &str, target_obj: &str) -> Result<(), ChainError> {
        self.selected
            .lock()
            .await
            .push((group_name.to_owned(), target_obj.to_owned()));
        Ok(())
    }

    async fn get_group_selected(&self, group_name: &str) -> Result<Option<String>, ChainError> {
        Ok(self
            .selected
            .lock()
            .await
            .iter()
            .rev()
            .find(|(g, _)| g == group_name)
            .map(|(_, t)| t.clone()))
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

    async fn is_network_online(&self) -> bool {
        self.online.load(Ordering::Relaxed)
    }
}

struct StubClock(AtomicU64);
impl Clock for StubClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn build_backup_only_workspace(pool: &AssetPool, mode: RoutingMode) -> ChainWorkspaceConfig {
    let sub = pool.subscription("s1").unwrap();
    let r1 = sub.nodes[0].to_node_ref();
    let r2 = sub.nodes[1].to_node_ref();
    let exit_node = sub.nodes[4].to_node_ref();
    ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            mode,
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_a".to_owned(),
            },
            global_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_a".to_owned(),
            },
            ..Default::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_a".to_owned(),
            display_name: "Exit-A".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Candidate,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: Vec::new(),
                    instance_id: None,
                }],
                max_hops: 1,
                ..Default::default()
            },
            manual_route: ManualRouteConfig {
                edges: vec![
                    ManualGraphEdge {
                        id: "e1".to_owned(),
                        from: GraphEndpoint::Local,
                        to: GraphEndpoint::Node { node: r1 },
                        source_handle: None,
                        target_handle: None,
                        priority: ManualEdgePriority::Backup,
                    },
                    ManualGraphEdge {
                        id: "e2".to_owned(),
                        from: GraphEndpoint::Local,
                        to: GraphEndpoint::Node { node: r2 },
                        source_handle: None,
                        target_handle: None,
                        priority: ManualEdgePriority::Backup,
                    },
                ],
                strict_manual_only: false,
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[tokio::test]
async fn custom_routes_without_direct_edge_never_compile_direct_and_preserve_on_global_switch() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", TEST_YAML)]).unwrap();
    let ws_rule = build_backup_only_workspace(&pool, RoutingMode::Rule);
    let compiled_rule = compile_workspace(&ws_rule, &pool, 17899).unwrap();
    let info = &compiled_rule.compiled_exits["exit_a"];

    // Custom anchored routes without a Local->Exit edge must not inject 0-hop Direct.
    assert!(!info.paths.iter().any(|p| p.origin == PathOrigin::Direct));
    let manual_second = info.paths[1].clone();

    let gw = Arc::new(StubGw::online());
    gw.delays
        .lock()
        .await
        .insert(info.paths[0].obj_name.clone(), Err("down".to_owned()));
    gw.delays.lock().await.insert(manual_second.obj_name.clone(), Ok(45));
    gw.ips
        .lock()
        .await
        .insert(manual_second.obj_name.clone(), "80.174.176.197".to_owned());

    let engine = ExitGuardEngine::new(
        Arc::clone(&gw),
        Arc::new(StubClock(AtomicU64::new(1000))),
        ProbeSettings::default(),
    );
    engine.sync_compilation(&compiled_rule, ProbeSettings::default()).await;
    engine.probe_board_exits_initial(CancellationToken::new()).await;

    let snap_before = engine.snapshot_telemetry().await;
    assert_eq!(
        snap_before["exit_a"].active_path_id.as_deref(),
        Some(manual_second.path_id.as_str())
    );
    // Only ManualBackup paths exist -> not marked degraded ("自定义路径", not "手动降级备选").
    assert!(matches!(
        snap_before["exit_a"].state,
        ExitRuntimeState::ManualRunning { degraded: false, .. }
    ));

    // Switching Rule -> Global preserves active verified manual path and places exit selector first in GLOBAL.
    let ws_global = build_backup_only_workspace(&pool, RoutingMode::Global);
    let compiled_global = compile_workspace(&ws_global, &pool, 17899).unwrap();
    let global_proxies = compiled_global
        .config
        .get("proxy-groups")
        .and_then(Value::as_sequence)
        .unwrap()
        .iter()
        .find(|g| g.get("name").and_then(Value::as_str) == Some("GLOBAL"))
        .and_then(|g| g.get("proxies"))
        .and_then(Value::as_sequence)
        .unwrap();
    assert_eq!(global_proxies[0].as_str(), Some("_co.exit_a.sel"));

    engine
        .sync_compilation(&compiled_global, ProbeSettings::default())
        .await;
    let snap_after = engine.snapshot_telemetry().await;
    assert_eq!(
        snap_after["exit_a"].active_path_id.as_deref(),
        Some(manual_second.path_id.as_str())
    );
    assert!(matches!(
        snap_after["exit_a"].state,
        ExitRuntimeState::ManualRunning { degraded: false, .. }
    ));
}

#[tokio::test]
async fn offline_and_bulk_timeout_skip_history_recording_and_pre_switch_aborts_dead_target() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", TEST_YAML)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    let exit_node = sub.nodes[4].to_node_ref();
    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_auto".to_owned(),
            },
            ..Default::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_auto".to_owned(),
            display_name: "Auto".to_owned(),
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
                max_per_entry: 4,
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_auto"];
    let p0 = info.paths[0].clone();
    let p1 = info.paths[1].clone();

    let gw = Arc::new(StubGw::online());
    gw.online.store(false, Ordering::Relaxed);
    let clock = Arc::new(StubClock(AtomicU64::new(1_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    // 1. Offline round -> zero history recorded.
    engine.rank_tick_exit("exit_auto").await.unwrap();
    let hist = engine.export_history_store().await;
    assert!(hist.envs.is_empty());

    // 2. Online, but subscription s1 experiences 100% node timeouts -> bulk failure excluded from history.
    gw.online.store(true, Ordering::Relaxed);
    gw.delays.lock().await.insert("DIRECT".to_owned(), Ok(20));
    clock.0.store(20_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_auto").await.unwrap();
    let hist_after_bulk = engine.export_history_store().await;
    assert!(hist_after_bulk.envs.is_empty());

    // 3. Opt 4: Manual path override rejects unreachable target instead of switching.
    let err = engine.apply_path_override("exit_auto", &p1.obj_name).await.unwrap_err();
    assert!(err.to_string().contains("不可达"));
    let snap = engine.snapshot_telemetry().await;
    assert_eq!(snap["exit_auto"].active_path_id.as_deref(), Some(p0.path_id.as_str()));

    // 4. Opt 3: Pending failure helper tracks first timeout cleanly.
    gw.delays
        .lock()
        .await
        .insert(p0.obj_name.clone(), Err("timeout".to_owned()));
    engine.tick_exit("exit_auto").await.unwrap();
    assert!(engine.has_pending_failure("exit_auto").await);
}
