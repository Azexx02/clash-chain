#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::ThroughputSample;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, ManualPathSpec,
    ManualRouteConfig, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::{ExitRuntimeState, FreezeReason};
use chain_outbound::{AssetPool, ChainError, GuardSupervisor, compile_mode_2a};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;

const SUB_A_YAML: &str = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "SG-01", type: ss, server: sg1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
"#;

const SUB_B_YAML: &str = r#"
proxies:
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct MockGateway {
    delays: Mutex<HashMap<(String, String), Result<u32, String>>>,
    ips: Mutex<HashMap<String, Result<String, String>>>,
    selections: Mutex<Vec<(String, String)>>,
    probe_calls: AtomicU64,
}

#[async_trait]
impl MihomoGateway for MockGateway {
    async fn delay_proxy(&self, obj_name: &str, url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.probe_calls.fetch_add(1, Ordering::Relaxed);
        let map = self.delays.lock().await;
        match map.get(&(obj_name.to_owned(), url.to_owned())) {
            Some(Ok(rtt)) => Ok(*rtt),
            Some(Err(msg)) => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: msg.clone(),
            }),
            None => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: format!("missing mock delay for {obj_name} -> {url}"),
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
        let selections = self.selections.lock().await;
        Ok(selections
            .iter()
            .rev()
            .find(|(g, _)| g == group_name)
            .map(|(_, t)| t.clone()))
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        match self.ips.lock().await.get(path_obj) {
            Some(Ok(ip)) => Ok(ip.clone()),
            Some(Err(msg)) => Err(ChainError::IpProbe { detail: msg.clone() }),
            None => Err(ChainError::IpProbe {
                detail: format!("no mock IP for {path_obj}"),
            }),
        }
    }

    async fn measure_throughput(
        &self,
        _path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        Ok(ThroughputSample {
            ttfb_ms: 80,
            throughput_kbps: 20_000,
            bytes_transferred: 512 * 1024,
            elapsed_ms: 200,
        })
    }
}

struct MockClock(AtomicU64);

impl Clock for MockClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn sample_pool() -> AssetPool {
    AssetPool::from_raw_yaml([("s1", "SubA", SUB_A_YAML), ("s2", "SubB", SUB_B_YAML)]).unwrap()
}

fn make_exit(pool: &AssetPool) -> ChainExitConfig {
    let hk = pool.subscription("s1").unwrap().nodes[0].to_node_ref();
    let sg = pool.subscription("s1").unwrap().nodes[1].to_node_ref();
    let us_exit = pool.subscription("s2").unwrap().nodes[0].to_node_ref();
    ChainExitConfig {
        id: "exit_us".to_owned(),
        display_name: "US-Office".to_owned(),
        exit_node: us_exit,
        board_id: "default".to_owned(),
        direct_to_exit: DirectToExitPolicy::FallbackOnly,
        paused: false,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![RelaySourceItem::Subscription {
                source_id: "s1".to_owned(),
                label: "SubA".to_owned(),
                exclude: Vec::new(),
                instance_id: None,
            }],
            tier2_sources: Vec::new(),
            exclude: Vec::new(),
            max_per_entry: 2,
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            primary: Some(ManualPathSpec {
                hops: vec![hk],
                ..Default::default()
            }),
            backups: vec![ManualPathSpec {
                hops: vec![sg],
                ..Default::default()
            }],
            strict_manual_only: false,
            ..ManualRouteConfig::default()
        },
    }
}

#[tokio::test]
async fn guard_escalates_on_failure_and_detects_ip_drift() {
    let pool = sample_pool();
    let exit = make_exit(&pool);
    let workspace = ChainWorkspaceConfig {
        version: 1,
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            layer1_claims: Vec::new(),
            layer2_engine: Layer2Engine::default(),
            default_outbound: OutboundTarget::ChainExit {
                exit_id: exit.id.clone(),
            },
            global_outbound: OutboundTarget::Direct,
        },
        chain_exits: vec![exit],
        probe: ProbeSettings::default(),
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_mode_2a(&workspace, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let primary_obj = info.paths[0].obj_name.clone();
    let backup_obj = info.paths[1].obj_name.clone();

    let gateway = Arc::new(MockGateway::default());
    let target0 = workspace.probe.targets[0].clone();
    {
        let mut delays = gateway.delays.lock().await;
        delays.insert((primary_obj.clone(), target0.clone()), Ok(120));
        delays.insert((backup_obj.clone(), target0.clone()), Ok(150));
    }
    {
        let mut ips = gateway.ips.lock().await;
        ips.insert(primary_obj.clone(), Ok("80.174.176.197".to_owned()));
        ips.insert(backup_obj.clone(), Ok("80.174.176.197".to_owned()));
    }

    let clock = Arc::new(MockClock(AtomicU64::new(1_000)));
    let engine = Arc::new(ExitGuardEngine::new(
        Arc::clone(&gateway),
        Arc::clone(&clock),
        workspace.probe.clone(),
    ));
    engine.sync_compilation(&compiled, workspace.probe.clone()).await;

    engine.tick_exit("exit_us").await.unwrap();
    let snap = engine.snapshot_telemetry().await;
    assert_eq!(snap["exit_us"].baseline_exit_ip.as_deref(), Some("80.174.176.197"));

    gateway
        .delays
        .lock()
        .await
        .insert((primary_obj, target0), Err("timeout".to_owned()));
    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();

    let snap2 = engine.snapshot_telemetry().await;
    assert_eq!(snap2["exit_us"].active_path_obj.as_deref(), Some(backup_obj.as_str()));
    assert!(matches!(
        snap2["exit_us"].state,
        ExitRuntimeState::ManualRunning { degraded: true, .. }
    ));

    gateway.ips.lock().await.insert(backup_obj, Ok("1.2.3.4".to_owned()));
    let check = engine.verify_exit_ip("exit_us").await.unwrap();
    assert!(!check.matches_baseline);
    let snap3 = engine.snapshot_telemetry().await;
    assert!(matches!(
        snap3["exit_us"].state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. }
        }
    ));
}

#[tokio::test]
async fn guard_attributes_exit_unreachable_and_handles_target_control() {
    let pool = sample_pool();
    let mut exit = make_exit(&pool);
    exit.direct_to_exit = DirectToExitPolicy::Off;
    exit.manual_route.backups.clear();
    exit.manual_route.strict_manual_only = true;

    let workspace = ChainWorkspaceConfig {
        version: 1,
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            layer1_claims: Vec::new(),
            layer2_engine: Layer2Engine::default(),
            default_outbound: OutboundTarget::ChainExit {
                exit_id: exit.id.clone(),
            },
            global_outbound: OutboundTarget::Direct,
        },
        chain_exits: vec![exit],
        probe: ProbeSettings::default(),
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_mode_2a(&workspace, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let primary_obj = info.paths[0].obj_name.clone();
    let relay_name = info.relay_names[0].clone();
    let target0 = workspace.probe.targets[0].clone();
    let target1 = workspace.probe.targets[1].clone();

    let gateway = Arc::new(MockGateway::default());
    gateway
        .delays
        .lock()
        .await
        .insert((primary_obj.clone(), target1.clone()), Ok(88));
    gateway
        .delays
        .lock()
        .await
        .insert((relay_name.clone(), target1), Ok(40));

    let clock = Arc::new(MockClock(AtomicU64::new(1_000)));
    let engine = Arc::new(ExitGuardEngine::new(
        Arc::clone(&gateway),
        Arc::clone(&clock),
        workspace.probe.clone(),
    ));
    engine.sync_compilation(&compiled, workspace.probe.clone()).await;

    // Two failures on targets[0], but targets[1] succeeds -> switches probe target without false alarm.
    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();
    let snap = engine.snapshot_telemetry().await;
    assert!(matches!(
        snap["exit_us"].state,
        ExitRuntimeState::ManualRunning { degraded: false, .. }
    ));

    // Now fail targets[1] and targets[0] too -> relay control check succeeds -> ExitUnreachable.
    gateway.delays.lock().await.remove(&(primary_obj, target0));
    let mut delays = gateway.delays.lock().await;
    delays.clear();
    delays.insert((relay_name, workspace.probe.targets[1].clone()), Ok(40));
    drop(delays);

    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();
    let snap2 = engine.snapshot_telemetry().await;
    assert!(matches!(
        snap2["exit_us"].state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::ExitUnreachable
        }
    ));

    let supervisor = GuardSupervisor::new();
    let dormant_only: BTreeSet<String> = BTreeSet::new();
    supervisor.restart(Arc::clone(&engine), &dormant_only, 60).await;
    supervisor.stop().await;
}
