#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::ThroughputSample;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, ManualRouteConfig,
    OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::{ExitRuntimeState, FreezeReason};
use chain_outbound::{AssetPool, ChainError, compile_mode_2a};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct FailoverMockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    ips: Mutex<HashMap<String, String>>,
    selections: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl MihomoGateway for FailoverMockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        let entry = self.delays.lock().await.get(obj_name).cloned();
        match entry {
            Some(Ok(rtt)) => Ok(rtt),
            Some(Err(detail)) => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail,
            }),
            None => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: "timeout".to_owned(),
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
        Ok(self
            .selections
            .lock()
            .await
            .iter()
            .rev()
            .find(|(g, _)| g == group_name)
            .map(|(_, t)| t.clone()))
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _url: &str) -> Result<String, ChainError> {
        let ip = self.ips.lock().await.get(path_obj).cloned();
        ip.ok_or_else(|| ChainError::IpProbe {
            detail: "no mock ip".to_owned(),
        })
    }

    async fn measure_throughput(
        &self,
        _path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        Ok(ThroughputSample {
            ttfb_ms: 40,
            throughput_kbps: 20_000,
            bytes_transferred: 262_144,
            elapsed_ms: 150,
        })
    }
}

struct MockClock(AtomicU64);

impl Clock for MockClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn build_many_relays_workspace(relay_count: usize) -> (AssetPool, ChainWorkspaceConfig) {
    let mut sub_yaml = String::from("proxies:\n");
    for i in 0..relay_count {
        let name = if i + 1 == relay_count {
            format!("Alive-JP-{i:02}")
        } else {
            format!("Dead-Relay-{i:02}")
        };
        let domain = if i + 1 == relay_count {
            "alive-jp.example.com".to_owned()
        } else {
            format!("dead-{i:02}.example.com")
        };
        sub_yaml.push_str(&format!(
            "  - {{ name: \"{name}\", type: ss, server: {domain}, port: 8388, cipher: aes-128-gcm, password: p }}\n"
        ));
    }
    let exit_yaml = "proxies:\n  - { name: \"US-Exit\", type: socks5, server: 99.88.77.66, port: 1080 }\n";
    let pool =
        AssetPool::from_raw_yaml([("relays", "Relays", sub_yaml.as_str()), ("exits", "Exits", exit_yaml)]).unwrap();
    let exit_ref = pool.subscription("exits").unwrap().nodes[0].to_node_ref();
    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            layer2_engine: Layer2Engine::default(),
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_us".to_owned(),
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US-Fixed".to_owned(),
            exit_node: exit_ref,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    source_id: "relays".to_owned(),
                    label: "Relays".to_owned(),
                    exclude: Vec::new(),
                    instance_id: None,
                }],
                max_per_entry: 16,
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        probe: ProbeSettings::default(),
        ..ChainWorkspaceConfig::default()
    };
    (pool, ws)
}

#[tokio::test]
async fn failover_sweeps_beyond_first_twelve_and_switches_to_reachable_route() {
    let (pool, ws) = build_many_relays_workspace(14);
    let compiled = compile_mode_2a(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_us"];
    assert!(info.paths.len() >= 14);
    let alive_path = info
        .paths
        .iter()
        .find(|p| p.entry_domain == "alive-jp.example.com")
        .unwrap()
        .clone();

    let gw = Arc::new(FailoverMockGateway::default());
    gw.delays.lock().await.insert(info.paths[0].obj_name.clone(), Ok(45));
    gw.ips
        .lock()
        .await
        .insert(info.paths[0].obj_name.clone(), "99.88.77.66".to_owned());
    gw.delays.lock().await.insert(alive_path.obj_name.clone(), Ok(65));
    gw.ips
        .lock()
        .await
        .insert(alive_path.obj_name.clone(), "99.88.77.66".to_owned());

    let clock = Arc::new(MockClock(AtomicU64::new(10_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ws.probe.clone());
    engine.sync_compilation(&compiled, ws.probe.clone()).await;
    engine.tick_exit("exit_us").await.unwrap();

    // Active path dies while 12 earlier candidates are also dead; Wave 2+ finds alive-jp (#13+).
    gw.delays.lock().await.remove(&info.paths[0].obj_name);
    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();

    let snap = engine.snapshot_telemetry().await;
    assert_eq!(
        snap["exit_us"].active_path_obj.as_deref(),
        Some(alive_path.obj_name.as_str())
    );
    assert!(matches!(snap["exit_us"].state, ExitRuntimeState::DegradedGuard { .. }));
}

#[tokio::test]
async fn failover_recovers_from_transient_freeze_via_tripped_rescue_wave() {
    let (pool, ws) = build_many_relays_workspace(4);
    let compiled = compile_mode_2a(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_us"];
    let rescue_path = info.paths.last().unwrap().clone();

    let gw = Arc::new(FailoverMockGateway::default());
    gw.delays.lock().await.insert(info.paths[0].obj_name.clone(), Ok(40));
    gw.ips
        .lock()
        .await
        .insert(info.paths[0].obj_name.clone(), "99.88.77.66".to_owned());

    let clock = Arc::new(MockClock(AtomicU64::new(20_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ws.probe.clone());
    engine.sync_compilation(&compiled, ws.probe.clone()).await;
    engine.tick_exit("exit_us").await.unwrap();

    // All paths fail -> freezes as NetworkOrRelayDown with breakers tripped.
    gw.delays.lock().await.clear();
    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();
    let frozen = engine.snapshot_telemetry().await;
    assert!(matches!(
        frozen["exit_us"].state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::NetworkOrRelayDown
        }
    ));

    // One tripped path recovers shortly after -> next failover rescues & unfreezes without waiting 300s.
    clock.0.store(20_010, Ordering::Relaxed);
    gw.delays.lock().await.insert(rescue_path.obj_name.clone(), Ok(55));
    gw.ips
        .lock()
        .await
        .insert(rescue_path.obj_name.clone(), "99.88.77.66".to_owned());
    engine.tick_exit("exit_us").await.unwrap();
    let rescued = engine.snapshot_telemetry().await;
    assert_eq!(
        rescued["exit_us"].active_path_obj.as_deref(),
        Some(rescue_path.obj_name.as_str())
    );
    assert!(matches!(
        rescued["exit_us"].state,
        ExitRuntimeState::DegradedGuard { .. }
    ));

    // Next health check promotes rescued path to steady running state.
    engine.tick_exit("exit_us").await.unwrap();
    let recovered = engine.snapshot_telemetry().await;
    assert_eq!(
        recovered["exit_us"].active_path_obj.as_deref(),
        Some(rescue_path.obj_name.as_str())
    );
    assert!(matches!(
        recovered["exit_us"].state,
        ExitRuntimeState::AutoSteady { .. }
    ));
}

#[tokio::test]
async fn initial_probe_recovers_unreachable_freeze_but_preserves_ip_drift_freeze() {
    let (pool, ws) = build_many_relays_workspace(3);
    let compiled = compile_mode_2a(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_us"];
    let path1 = info.paths[1].clone();

    let gw = Arc::new(FailoverMockGateway::default());
    gw.delays.lock().await.insert(info.paths[0].obj_name.clone(), Ok(40));
    gw.ips
        .lock()
        .await
        .insert(info.paths[0].obj_name.clone(), "99.88.77.66".to_owned());

    let clock = Arc::new(MockClock(AtomicU64::new(30_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ws.probe.clone());
    engine.sync_compilation(&compiled, ws.probe.clone()).await;
    engine.tick_exit("exit_us").await.unwrap();

    gw.delays.lock().await.clear();
    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();
    assert!(matches!(
        engine.snapshot_telemetry().await["exit_us"].state,
        ExitRuntimeState::Frozen { .. }
    ));

    // Route becomes reachable -> initial probe recovers from NetworkOrRelayDown/ExitUnreachable freeze.
    gw.delays.lock().await.insert(path1.obj_name.clone(), Ok(50));
    gw.ips
        .lock()
        .await
        .insert(path1.obj_name.clone(), "99.88.77.66".to_owned());
    engine.probe_board_exits_initial(CancellationToken::new()).await;
    let recovered = engine.snapshot_telemetry().await;
    assert_eq!(
        recovered["exit_us"].active_path_obj.as_deref(),
        Some(path1.obj_name.as_str())
    );
    assert!(matches!(
        recovered["exit_us"].state,
        ExitRuntimeState::AutoSteady { .. }
    ));

    // IP drift remains hard-frozen across initial probe.
    gw.ips.lock().await.insert(path1.obj_name.clone(), "1.2.3.4".to_owned());
    engine.verify_exit_ip("exit_us").await.unwrap();
    gw.ips
        .lock()
        .await
        .insert(path1.obj_name.clone(), "99.88.77.66".to_owned());
    engine.probe_board_exits_initial(CancellationToken::new()).await;
    assert!(matches!(
        engine.snapshot_telemetry().await["exit_us"].state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. }
        }
    ));
}
