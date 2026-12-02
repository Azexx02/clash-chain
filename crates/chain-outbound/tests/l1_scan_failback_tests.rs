#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, ManualPathSpec,
    ManualRouteConfig, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode,
};
use chain_outbound::telemetry::ExitRuntimeState;
use chain_outbound::{
    AssetPool, ChainError, ThroughputSample, compile_workspace, parse_workspace_yaml_with_migration,
    run_manual_funnel_scan,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const SUB1_YAML: &str = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "SG-02", type: ss, server: sg2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
proxy-groups:
  - { name: "Streaming", type: select, proxies: ["HK-01", "SG-02", "缺失提示节点"] }
"#;

const AUX_YAML: &str = r#"
proxies:
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
  - { name: "HK-01", type: ss, server: hk9.aux.example.com, port: 8388, cipher: aes-128-gcm, password: "p9" }
"#;

#[derive(Default)]
struct L1MockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    throughputs: Mutex<HashMap<String, ThroughputSample>>,
    ips: Mutex<HashMap<String, String>>,
    selections: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl MihomoGateway for L1MockGateway {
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
        let map = self.selections.lock().await;
        Ok(map.iter().rev().find(|(g, _)| g == group_name).map(|(_, t)| t.clone()))
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        self.ips
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: format!("no ip for {path_obj}"),
            })
    }

    async fn measure_throughput(
        &self,
        path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        self.throughputs
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: format!("no sample for {path_obj}"),
            })
    }
}

struct MockClock(AtomicU64);

impl Clock for MockClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

const fn tp(ttfb_ms: u32, kbps: u32) -> ThroughputSample {
    ThroughputSample {
        ttfb_ms,
        throughput_kbps: kbps,
        bytes_transferred: 512_000,
        elapsed_ms: 150,
    }
}

fn load_pool() -> AssetPool {
    AssetPool::from_raw_yaml([("p1", "Sub1", SUB1_YAML), ("s2", "Aux", AUX_YAML)]).unwrap()
}

fn single_exit_ws(
    pool: &AssetPool,
    relay_pool: RelayPoolConfig,
    manual_route: ManualRouteConfig,
) -> ChainWorkspaceConfig {
    let exit_node = pool.subscription("s2").unwrap().nodes[0].to_node_ref();
    ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_us".to_owned(),
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool,
            manual_route,
        }],
        ..ChainWorkspaceConfig::default()
    }
}

#[test]
fn legacy_mode2b_workspace_migrates_cleanly_to_mode2a() {
    let legacy_yaml = r"
version: 1
routing:
  mode: rule
  layer1Claims: []
  layer2Engine:
    type: primarySubscription
    primary_source_id: R6Bm1w3mf4rY
  defaultOutbound:
    kind: primaryGroup
    group_name: Streaming
  globalOutbound:
    kind: primaryGroup
    group_name: Proxy
chainExits: []
";
    let (ws, migrated) = parse_workspace_yaml_with_migration(legacy_yaml).unwrap();
    assert!(migrated);
    assert!(matches!(
        ws.routing.layer2_engine,
        Layer2Engine::Builtin { cn_direct: true, .. }
    ));
    assert_eq!(ws.routing.default_outbound, OutboundTarget::Direct);
    assert_eq!(ws.routing.global_outbound, OutboundTarget::Direct);

    let reserialized = serde_yaml_ng::to_string(&ws).unwrap();
    let (_, migrated_again) = parse_workspace_yaml_with_migration(&reserialized).unwrap();
    assert!(!migrated_again);
}

#[tokio::test]
async fn funnel_scan_prunes_detour_and_admits_bridge_bypass() {
    let pool = load_pool();
    let hk = pool.subscription("p1").unwrap().nodes[0].to_node_ref();
    let sg = pool.subscription("p1").unwrap().nodes[1].to_node_ref();
    let relay_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Split2Tier,
        tier1_sources: vec![
            RelaySourceItem::Node { node: hk.clone() },
            RelaySourceItem::Node { node: sg.clone() },
        ],
        tier2_sources: vec![
            RelaySourceItem::Node { node: sg.clone() },
            RelaySourceItem::Node { node: hk.clone() },
        ],
        exclude: Vec::new(),
        max_per_entry: 2,
        ..RelayPoolConfig::default()
    };
    let workspace = single_exit_ws(&pool, relay_pool, ManualRouteConfig::default());

    let compiled = compile_workspace(&workspace, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let p_hk_only = info.paths.iter().find(|p| p.hops == vec![hk.clone()]).unwrap();
    let p_sg_only = info.paths.iter().find(|p| p.hops == vec![sg.clone()]).unwrap();
    let p_hk_sg = info
        .paths
        .iter()
        .find(|p| p.hops == vec![hk.clone(), sg.clone()])
        .unwrap();
    let p_sg_hk = info
        .paths
        .iter()
        .find(|p| p.hops == vec![sg.clone(), hk.clone()])
        .unwrap();

    let gw = L1MockGateway::default();
    {
        let mut delays = gw.delays.lock().await;
        delays.insert("p1::HK-01".to_owned(), Ok(25));
        delays.insert("p1::SG-02".to_owned(), Ok(35));
        delays.insert(p_hk_only.obj_name.clone(), Ok(100));
        delays.insert(p_sg_only.obj_name.clone(), Err("timeout".to_owned()));
        delays.insert(p_hk_sg.obj_name.clone(), Ok(400));
        delays.insert(p_sg_hk.obj_name.clone(), Ok(220));
    }
    gw.throughputs
        .lock()
        .await
        .insert(p_sg_hk.obj_name.clone(), tp(90, 45_000));
    gw.ips
        .lock()
        .await
        .insert(p_sg_hk.obj_name.clone(), "80.174.176.197".to_owned());

    let report = run_manual_funnel_scan(
        info,
        &ProbeSettings::default(),
        &gw,
        Some("80.174.176.197"),
        CancellationToken::new(),
    )
    .await
    .unwrap();

    assert!(!report.cancelled);
    let hk_sg_entry = report.entries.iter().find(|e| e.path_id == p_hk_sg.path_id).unwrap();
    assert!(hk_sg_entry.pruned_reason.as_deref().unwrap().contains("Detour"));

    let sg_hk_entry = report.entries.iter().find(|e| e.path_id == p_sg_hk.path_id).unwrap();
    assert!(sg_hk_entry.bridge_bypass);
    assert_eq!(report.recommended_path_id.as_deref(), Some(p_sg_hk.path_id.as_str()));
}

#[tokio::test]
async fn manual_primary_recovers_after_cooldown_and_three_healthy_checks() {
    let pool = load_pool();
    let hk = pool.subscription("p1").unwrap().nodes[0].to_node_ref();
    let sg = pool.subscription("p1").unwrap().nodes[1].to_node_ref();
    let manual = ManualRouteConfig {
        primary: Some(ManualPathSpec {
            hops: vec![hk],
            ..Default::default()
        }),
        backups: vec![ManualPathSpec {
            hops: vec![sg],
            ..Default::default()
        }],
        strict_manual_only: true,
        ..ManualRouteConfig::default()
    };
    let workspace = single_exit_ws(&pool, RelayPoolConfig::default(), manual);

    let compiled = compile_workspace(&workspace, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let primary_obj = info.paths[0].obj_name.clone();
    let backup_obj = info.paths[1].obj_name.clone();

    let gw = Arc::new(L1MockGateway::default());
    let clock = Arc::new(MockClock(AtomicU64::new(1_000)));
    {
        let mut ips = gw.ips.lock().await;
        ips.insert(primary_obj.clone(), "80.174.176.197".to_owned());
        ips.insert(backup_obj.clone(), "80.174.176.197".to_owned());
        drop(ips);
        let mut delays = gw.delays.lock().await;
        delays.insert(primary_obj.clone(), Err("down".to_owned()));
        delays.insert(backup_obj.clone(), Ok(90));
    }

    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();
    let after_fail = engine.snapshot_telemetry().await;
    assert_eq!(
        after_fail.get("exit_us").unwrap().active_path_obj.as_deref(),
        Some(backup_obj.as_str())
    );

    gw.delays.lock().await.insert(primary_obj.clone(), Ok(45));
    clock.0.store(2_000, Ordering::Relaxed);

    for _ in 0..3 {
        engine.tick_exit("exit_us").await.unwrap();
    }
    let after_recover = engine.snapshot_telemetry().await;
    let tel = after_recover.get("exit_us").unwrap();
    assert_eq!(tel.active_path_obj.as_deref(), Some(primary_obj.as_str()));
    assert!(matches!(
        tel.state,
        ExitRuntimeState::ManualRunning { degraded: false, .. }
    ));
}
