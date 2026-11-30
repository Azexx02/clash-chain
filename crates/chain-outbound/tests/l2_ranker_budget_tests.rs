#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, OutboundTarget,
    ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::{ExitRuntimeState, FreezeReason};
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_workspace};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;

const PRIMARY_YAML: &str = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "SG-02", type: ss, server: sg2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "JP-03", type: ss, server: jp3.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
proxy-groups:
  - { name: "Streaming", type: select, proxies: ["HK-01", "SG-02", "JP-03"] }
rules:
  - MATCH,Streaming
"#;

const EXIT_YAML: &str = r#"
proxies:
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct L2MockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    throughputs: Mutex<HashMap<String, ThroughputSample>>,
    ips: Mutex<HashMap<String, String>>,
    selections: Mutex<Vec<(String, String)>>,
    probe_calls: AtomicU64,
    tp_calls: AtomicU64,
}

#[async_trait]
impl MihomoGateway for L2MockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.probe_calls.fetch_add(1, Ordering::Relaxed);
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

    async fn fetch_exit_ip(&self, path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        self.ips
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: format!("missing mock ip for {path_obj}"),
            })
    }

    async fn measure_throughput(
        &self,
        path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        self.tp_calls.fetch_add(1, Ordering::Relaxed);
        self.throughputs
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: format!("missing mock tp for {path_obj}"),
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
        bytes_transferred: 100_000,
        elapsed_ms: 100,
    }
}

fn setup_workspace(mode2b: bool) -> (AssetPool, ChainWorkspaceConfig) {
    let pool = AssetPool::from_raw_yaml([("p1", "Primary", PRIMARY_YAML), ("s2", "Aux", EXIT_YAML)]).unwrap();
    let exit_node = pool.subscription("s2").unwrap().nodes[0].to_node_ref();
    let nodes: Vec<_> = pool
        .subscription("p1")
        .unwrap()
        .nodes
        .iter()
        .take(3)
        .map(|n| RelaySourceItem::Node { node: n.to_node_ref() })
        .collect();
    let layer2_engine = if mode2b {
        Layer2Engine::PrimarySubscription {
            primary_source_id: "p1".to_owned(),
        }
    } else {
        Layer2Engine::default()
    };
    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            layer2_engine,
            default_outbound: if mode2b {
                OutboundTarget::Direct
            } else {
                OutboundTarget::ChainExit {
                    exit_id: "exit_us".to_owned(),
                }
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US-Static".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: nodes,
                ..RelayPoolConfig::default()
            },
            manual_route: Default::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };
    (pool, ws)
}

#[tokio::test]
async fn layer2b_dynamic_active_set_wakes_and_sleeps_zero_probes() {
    let (pool, ws) = setup_workspace(true);
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    assert!(compiled.active_exit_ids.is_empty());

    let gw = Arc::new(L2MockGateway::default());
    let clock = Arc::new(MockClock(AtomicU64::new(100)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    // Dormant exit triggers 0 probes.
    engine.tick_exit("exit_us").await.unwrap();
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert_eq!(gw.probe_calls.load(Ordering::Relaxed), 0);
    assert_eq!(gw.tp_calls.load(Ordering::Relaxed), 0);

    // Selecting fixed exit in Mode 2B Streaming group activates it.
    gw.select_group_proxy("Streaming", "_co.exit_us.sel").await.unwrap();
    let active = engine.refresh_dynamic_active_set().await;
    assert!(active.contains("exit_us"));
    let tel = engine.snapshot_telemetry().await;
    assert!(matches!(tel.get("exit_us").unwrap().state, ExitRuntimeState::ColdStart));

    // Selecting back to a normal proxy returns it to Dormant (zero probes).
    gw.select_group_proxy("Streaming", "HK-01").await.unwrap();
    let active_after = engine.refresh_dynamic_active_set().await;
    assert!(active_after.is_empty());
    let tel_after = engine.snapshot_telemetry().await;
    assert!(matches!(
        tel_after.get("exit_us").unwrap().state,
        ExitRuntimeState::Dormant
    ));
}

#[tokio::test]
async fn ranker_hysteresis_exploration_pin_and_ip_drift_redline() {
    let (pool, ws) = setup_workspace(false);
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let p_active = info.paths[0].obj_name.clone();
    let p_fast = info.paths[1].obj_name.clone();

    let gw = Arc::new(L2MockGateway::default());
    let clock = Arc::new(MockClock(AtomicU64::new(10_000)));
    for path in &info.paths {
        gw.delays.lock().await.insert(path.obj_name.clone(), Ok(80));
        gw.ips
            .lock()
            .await
            .insert(path.obj_name.clone(), "80.174.176.197".to_owned());
        gw.throughputs
            .lock()
            .await
            .insert(path.obj_name.clone(), tp(80, 10_000));
    }
    // Establish baseline IP via Guard tick first.
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine.tick_exit("exit_us").await.unwrap();

    // Challenger has +100% throughput (20,000 vs 10,000 Kbps).
    gw.throughputs.lock().await.insert(p_fast.clone(), tp(60, 20_000));

    // Round 1: consecutive_wins = 1 < K(2), should NOT switch yet.
    engine.rank_tick_exit("exit_us").await.unwrap();
    let r1 = engine.snapshot_telemetry().await;
    assert_eq!(r1["exit_us"].active_path_obj.as_deref(), Some(p_active.as_str()));

    // Round 2 after backoff schedule -> K = 2, promotes p_fast.
    clock.0.store(15_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    let r2 = engine.snapshot_telemetry().await;
    assert_eq!(r2["exit_us"].active_path_obj.as_deref(), Some(p_fast.as_str()));
    assert_eq!(r2["exit_us"].last_throughput_kbps, Some(20_000));

    // Cooldown + IP drift freeze check: p_third suddenly beats p_fast but reports drifted IP.
    let p_third = info.paths[2].obj_name.clone();
    gw.throughputs.lock().await.insert(p_third.clone(), tp(40, 50_000));
    gw.ips.lock().await.insert(p_third, "1.2.3.4".to_owned());

    clock.0.store(30_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    clock.0.store(45_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    // Single median-exceeding round reaches consecutive_wins=1, not K=2 yet.
    assert!(matches!(
        engine.snapshot_telemetry().await["exit_us"].state,
        ExitRuntimeState::AutoSteady { .. }
    ));

    clock.0.store(60_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();

    let r3 = engine.snapshot_telemetry().await;
    assert!(matches!(
        r3["exit_us"].state,
        ExitRuntimeState::Frozen {
            reason: FreezeReason::IpDrift { .. }
        }
    ));
}

#[tokio::test]
async fn budget_ledger_caps_spend_and_rolls_over_next_day() {
    let (pool, mut ws) = setup_workspace(false);
    ws.probe.per_exit_daily_budget_mb = 1;
    ws.probe.global_daily_budget_mb = 2;
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();

    let gw = Arc::new(L2MockGateway::default());
    let clock = Arc::new(MockClock(AtomicU64::new(86_400)));
    for path in &compiled.compiled_exits.get("exit_us").unwrap().paths {
        gw.delays.lock().await.insert(path.obj_name.clone(), Ok(50));
    }

    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ws.probe.clone());
    engine.sync_compilation(&compiled, ws.probe.clone()).await;

    // Seed 1 MiB spent -> budget exhausted for exit_us.
    engine.seed_budget_spend_for_test("exit_us", 1024 * 1024).await;
    engine.rank_tick_exit("exit_us").await.unwrap();
    let after_cap = engine.snapshot_telemetry().await;
    assert!(matches!(
        after_cap["exit_us"].state,
        ExitRuntimeState::DegradedGuard { .. }
    ));
    assert_eq!(gw.tp_calls.load(Ordering::Relaxed), 0);

    // Guard HTTP 204 tick still succeeds with budget exhausted.
    engine.tick_exit("exit_us").await.unwrap();
    assert!(gw.probe_calls.load(Ordering::Relaxed) >= 1);

    // Next UTC day rollover resets budget cleanly.
    clock.0.store(86_400 * 2 + 10, Ordering::Relaxed);
    assert_eq!(engine.budget_status().await.global_used_bytes, 0);
}

#[tokio::test]
async fn tier1_failback_promotes_healthy_1hop_from_2hop_at_85_percent() {
    let (pool, mut ws) = setup_workspace(false);
    let r1 = pool.subscription("p1").unwrap().nodes[0].to_node_ref();
    let r2 = pool.subscription("p1").unwrap().nodes[1].to_node_ref();
    ws.chain_exits[0].relay_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Split2Tier,
        tier1_sources: vec![RelaySourceItem::Node { node: r1 }],
        tier2_sources: vec![RelaySourceItem::Node { node: r2 }],
        exclude: Vec::new(),
        max_per_entry: 2,
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let p_1hop = info.paths[0].obj_name.clone();
    let p_2hop = info.paths.iter().find(|p| p.hops.len() == 2).unwrap().obj_name.clone();

    let gw = Arc::new(L2MockGateway::default());
    let clock = Arc::new(MockClock(AtomicU64::new(1_000)));
    gw.ips.lock().await.insert(p_1hop.clone(), "80.174.176.197".to_owned());
    gw.ips.lock().await.insert(p_2hop.clone(), "80.174.176.197".to_owned());
    // Fail 1-hop twice so Guard degrades to 2-hop first.
    gw.delays.lock().await.insert(p_1hop.clone(), Err("down".to_owned()));
    gw.delays.lock().await.insert(p_2hop.clone(), Ok(120));

    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine.tick_exit("exit_us").await.unwrap();
    engine.tick_exit("exit_us").await.unwrap();
    assert_eq!(
        engine.snapshot_telemetry().await["exit_us"].active_path_obj.as_deref(),
        Some(p_2hop.as_str())
    );

    // 1-hop recovers with 18,000 Kbps (90% of 2-hop's 20,000 Kbps, >= 85% tier1Failback rule).
    gw.delays.lock().await.insert(p_1hop.clone(), Ok(50));
    gw.throughputs.lock().await.insert(p_2hop.clone(), tp(90, 20_000));
    gw.throughputs.lock().await.insert(p_1hop.clone(), tp(50, 18_000));

    clock.0.store(2_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    clock.0.store(7_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert_eq!(
        engine.snapshot_telemetry().await["exit_us"].active_path_obj.as_deref(),
        Some(p_1hop.as_str())
    );
}
