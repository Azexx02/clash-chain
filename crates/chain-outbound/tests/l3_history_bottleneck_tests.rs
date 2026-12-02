#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::history::{HALF_LIFE_SECS, PathPriorRecord};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, OutboundTarget,
    ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::{
    AssetPool, ChainError, HistoryStore, ThroughputSample, TimeSlot, compile_workspace, compute_env_fingerprint,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use tokio::sync::Mutex;

const RELAYS_YAML: &str = r"
proxies:
  - { name: 'R1', type: ss, server: r1.example.com, port: 8388, cipher: aes-128-gcm, password: 'p1' }
  - { name: 'R2', type: ss, server: r2.example.com, port: 8388, cipher: aes-128-gcm, password: 'p2' }
  - { name: 'R3', type: ss, server: r3.example.com, port: 8388, cipher: aes-128-gcm, password: 'p3' }
";

const EXIT_YAML: &str = r"
proxies:
  - { name: 'US-Static', type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
";

#[derive(Default)]
struct L3MockGateway {
    delays: Mutex<HashMap<String, u32>>,
    throughputs: Mutex<HashMap<String, ThroughputSample>>,
    ips: Mutex<HashMap<String, String>>,
    tp_calls: AtomicU64,
}

#[async_trait]
impl MihomoGateway for L3MockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.delays
            .lock()
            .await
            .get(obj_name)
            .copied()
            .ok_or_else(|| ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: format!("missing delay for {obj_name}"),
            })
    }

    async fn select_group_proxy(&self, _group_name: &str, _target_obj: &str) -> Result<(), ChainError> {
        Ok(())
    }

    async fn get_group_selected(&self, _group_name: &str) -> Result<Option<String>, ChainError> {
        Ok(None)
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        Ok(self
            .ips
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .unwrap_or_else(|| "80.174.176.197".to_owned()))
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
                detail: format!("no sample for {path_obj}"),
            })
    }
}

struct ControlledClock {
    secs: AtomicU64,
    hour: AtomicU8,
}

impl Clock for ControlledClock {
    fn now_unix_secs(&self) -> u64 {
        self.secs.load(Ordering::Relaxed)
    }

    fn local_hour(&self) -> u8 {
        self.hour.load(Ordering::Relaxed)
    }
}

const fn tp(ttfb_ms: u32, kbps: u32) -> ThroughputSample {
    ThroughputSample {
        ttfb_ms,
        throughput_kbps: kbps,
        bytes_transferred: 200_000,
        elapsed_ms: 100,
    }
}

fn setup_l3_workspace() -> (AssetPool, ChainWorkspaceConfig) {
    let pool = AssetPool::from_raw_yaml([("s1", "Relays", RELAYS_YAML), ("s2", "Exit", EXIT_YAML)]).unwrap();
    let exit_node = pool.subscription("s2").unwrap().nodes[0].to_node_ref();
    let sources: Vec<_> = pool
        .subscription("s1")
        .unwrap()
        .nodes
        .iter()
        .map(|n| RelaySourceItem::Node { node: n.to_node_ref() })
        .collect();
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
            display_name: "US-Static".to_owned(),
            exit_node,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: sources,
                ..RelayPoolConfig::default()
            },
            manual_route: Default::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };
    (pool, ws)
}

#[test]
fn ewma_alpha_half_life_decay_and_all_day_fallback() {
    let mut rec = PathPriorRecord::default();
    rec.record(true, 10_000, 100, Some("1.1.1.1"), 1_000);
    rec.record(true, 20_000, 100, None, 1_100);
    rec.record(false, 0, 0, None, 1_200);

    assert!((rec.ewma_throughput_kbps - 13_000.0).abs() < 1e-6);
    assert!((rec.ewma_success - 0.7).abs() < 1e-6);

    let fresh = rec.decayed_score(1_200);
    let half_life_later = rec.decayed_score(1_200 + HALF_LIFE_SECS as u64);
    assert!((half_life_later / fresh - 0.5).abs() < 0.005);

    let mut store = HistoryStore::default();
    let env_fp = compute_env_fingerprint("home-wifi", "exit-fp");
    store.record_sample(&env_fp, TimeSlot::T3, "p_fast", true, 30_000, 80, None, 2_000);
    // Unseen slot T0 falls back seamlessly to all_day score.
    let t0_score = store.score_for(&env_fp, TimeSlot::T0, "p_fast", 2_000).unwrap();
    assert!(t0_score > 0.0);

    let encoded = store.to_json_string().unwrap();
    let decoded = HistoryStore::from_json_str(&encoded).unwrap();
    assert_eq!(decoded, store);
}

#[tokio::test]
async fn cold_start_picks_top1_prior_and_isolates_by_network_id() {
    let (pool, ws) = setup_l3_workspace();
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_us"];
    assert!(info.paths.len() >= 3);

    let mut store = HistoryStore::default();
    let env_home = compute_env_fingerprint("home-wifi", &info.exit_fingerprint);
    store.record_sample(
        &env_home,
        TimeSlot::T1,
        &info.paths[0].path_id,
        true,
        5_000,
        100,
        None,
        100,
    );
    store.record_sample(
        &env_home,
        TimeSlot::T1,
        &info.paths[2].path_id,
        true,
        40_000,
        60,
        None,
        100,
    );

    let gw = Arc::new(L3MockGateway::default());
    let clock = Arc::new(ControlledClock {
        secs: AtomicU64::new(200),
        hour: AtomicU8::new(10),
    });
    let engine = ExitGuardEngine::new(gw, clock, ProbeSettings::default());
    engine.load_history_store(store).await;
    engine.set_network_id("home-wifi".to_owned()).await;
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    let home_tel = engine.snapshot_telemetry().await;
    assert_eq!(
        home_tel["exit_us"].active_path_obj.as_deref(),
        Some(info.paths[2].obj_name.as_str())
    );

    engine.set_network_id("cafe-wifi".to_owned()).await;
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    let cafe_tel = engine.snapshot_telemetry().await;
    assert_eq!(
        cafe_tel["exit_us"].active_path_obj.as_deref(),
        Some(info.paths[0].obj_name.as_str())
    );
}

#[tokio::test]
async fn cross_slot_transition_triggers_lookahead_and_immediate_recheck() {
    let (pool, ws) = setup_l3_workspace();
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let gw = Arc::new(L3MockGateway::default());
    for (idx, p) in compiled.compiled_exits["exit_us"].paths.iter().enumerate() {
        gw.delays
            .lock()
            .await
            .insert(p.obj_name.clone(), 50 + u32::try_from(idx).unwrap() * 5);
        gw.throughputs
            .lock()
            .await
            .insert(p.obj_name.clone(), tp(80, 10_000 + u32::try_from(idx).unwrap() * 1_000));
    }

    let clock = Arc::new(ControlledClock {
        secs: AtomicU64::new(1_000),
        hour: AtomicU8::new(5), // T0
    });
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    // Initial tick + backoff ticks at T0 until 14,400s schedule.
    engine.rank_tick_exit("exit_us").await.unwrap();
    clock.secs.store(4_600, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    clock.secs.store(11_800, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    let before_t1 = gw.tp_calls.load(Ordering::Relaxed);

    // Move only +2000s (well within 14,400s backoff), crossing T0 -> T1: triggers immediately.
    clock.hour.store(7, Ordering::Relaxed);
    clock.secs.store(13_800, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert!(gw.tp_calls.load(Ordering::Relaxed) > before_t1);
    assert_eq!(
        engine.snapshot_telemetry().await["exit_us"].active_time_slot,
        Some(TimeSlot::T1)
    );

    // Cross into evening peak T3 while backed off: schedules 10-min buffer first, fires after +600s.
    let before_t3 = gw.tp_calls.load(Ordering::Relaxed);
    clock.hour.store(19, Ordering::Relaxed);
    clock.secs.store(15_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert_eq!(gw.tp_calls.load(Ordering::Relaxed), before_t3);
    assert_eq!(
        engine.snapshot_telemetry().await["exit_us"].active_time_slot,
        Some(TimeSlot::T3)
    );

    clock.secs.store(15_600, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert!(gw.tp_calls.load(Ordering::Relaxed) > before_t3);
}

#[tokio::test]
async fn exit_side_bottleneck_detected_across_3_entries_stretches_backoff() {
    let (pool, ws) = setup_l3_workspace();
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let gw = Arc::new(L3MockGateway::default());
    for (idx, p) in compiled.compiled_exits["exit_us"].paths.iter().enumerate() {
        gw.delays.lock().await.insert(p.obj_name.clone(), 40);
        // All 3 distinct entries cap closely around ~20,000 Kbps (within 5% spread <= 15%).
        gw.throughputs
            .lock()
            .await
            .insert(p.obj_name.clone(), tp(70, 19_500 + u32::try_from(idx).unwrap() * 400));
    }

    let clock = Arc::new(ControlledClock {
        secs: AtomicU64::new(10_000),
        hour: AtomicU8::new(10),
    });
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    engine.rank_tick_exit("exit_us").await.unwrap();
    let snap = engine.snapshot_telemetry().await;
    let hint = snap["exit_us"].bottleneck_hint.as_ref().expect("bottleneck expected");
    assert!(hint.detected);
    assert_eq!(hint.distinct_entries_sampled, 3);
    assert!(hint.ceiling_kbps >= 19_500);

    // 15,000s exceeds regular max backoff (14,400s), yet 21,600s bottleneck backoff skips probing.
    let tp_before = gw.tp_calls.load(Ordering::Relaxed);
    clock.secs.store(25_000, Ordering::Relaxed);
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert_eq!(gw.tp_calls.load(Ordering::Relaxed), tp_before);
}
