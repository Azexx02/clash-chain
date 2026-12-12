#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, Layer2Engine, ManualPathMode,
    ManualPathSpec, ManualRouteConfig, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode,
};
use chain_outbound::{
    AssetPool, ChainError, HistoryStore, ScanProgress, ScanStage, ThroughputSample, TimeSlot, compile_workspace,
    compute_env_fingerprint, run_manual_funnel_scan_with_progress, validate_exit_dag_with_pool,
};
use serde_yaml_ng::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const SUB_YAML: &str = r#"
proxies:
  - { name: "Dead-A", type: ss, server: dead-a.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "Live-B", type: ss, server: live-b.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "Live-C", type: ss, server: live-c.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct Stage3MockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    probed_objs: Mutex<Vec<String>>,
    throughputs: Mutex<HashMap<String, Result<ThroughputSample, String>>>,
    ips: Mutex<HashMap<String, String>>,
    ip_fetch_count: AtomicU64,
    selections: Mutex<Vec<(String, String)>>,
    stall_next_delay: Mutex<bool>,
}

#[async_trait]
impl MihomoGateway for Stage3MockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.probed_objs.lock().await.push(obj_name.to_owned());
        if *self.stall_next_delay.lock().await {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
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

    async fn get_group_selected(&self, _group_name: &str) -> Result<Option<String>, ChainError> {
        Ok(None)
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        self.ip_fetch_count.fetch_add(1, Ordering::Relaxed);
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
        match self.throughputs.lock().await.get(path_obj) {
            Some(Ok(sample)) => Ok(sample.clone()),
            Some(Err(msg)) => Err(ChainError::IpProbe { detail: msg.clone() }),
            None => Err(ChainError::IpProbe {
                detail: format!("no sample for {path_obj}"),
            }),
        }
    }
}

struct TzClock {
    unix_secs: AtomicU64,
    offset_secs: AtomicI32,
}

impl Clock for TzClock {
    fn now_unix_secs(&self) -> u64 {
        self.unix_secs.load(Ordering::Relaxed)
    }

    fn utc_offset_secs(&self) -> i32 {
        self.offset_secs.load(Ordering::Relaxed)
    }
}

fn load_pool() -> AssetPool {
    AssetPool::from_raw_yaml([("s1", "Sub", SUB_YAML)]).unwrap()
}

#[test]
fn dormant_exit_paths_present_in_probe_sel_and_excluded_nodes_respected() {
    let pool = load_pool();
    let sub = pool.subscription("s1").unwrap();
    let dead_a = sub.nodes[0].to_node_ref();
    let live_b = sub.nodes[1].to_node_ref();
    let us_exit = sub.nodes[3].to_node_ref();

    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::Direct,
            layer2_engine: Layer2Engine::Builtin {
                cn_direct: true,
                cn_direct_rules: Some(vec!["DOMAIN-SUFFIX,cn,DIRECT".to_owned()]),
                custom_direct: Vec::new(),
                custom_reject: Vec::new(),
                rule_sets: Vec::new(),
                subscription_policies: Vec::new(),
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Candidate,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![
                    RelaySourceItem::Node { node: dead_a.clone() },
                    RelaySourceItem::Node { node: live_b },
                ],
                exclude: vec![format!("fp:{}", dead_a.fingerprint)],
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        excluded_relay_nodes: vec![format!("{}:{}", dead_a.source_id, dead_a.fingerprint)],
        subscription_excluded_nodes: vec![format!("{}:{}", dead_a.source_id, dead_a.fingerprint)],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    assert!(compiled.active_exit_ids.is_empty());

    let info = compiled.compiled_exits.get("exit_us").unwrap();
    assert!(!info.paths.iter().any(|p| p.hops.contains(&dead_a)));

    let groups = compiled
        .config
        .get("proxy-groups")
        .and_then(Value::as_sequence)
        .unwrap();
    let probe_sel = groups
        .iter()
        .find(|g| g.get("name").and_then(Value::as_str) == Some("_co.probe_sel"))
        .unwrap();
    let has_default = probe_sel
        .get("proxies")
        .and_then(Value::as_sequence)
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .any(|name| name == info.default_path_obj);
    assert!(has_default);

    let rules = compiled.config.get("rules").and_then(Value::as_sequence).unwrap();
    assert!(rules.iter().any(|r| r.as_str() == Some("DOMAIN-SUFFIX,cn,DIRECT")));
    assert!(!rules.iter().any(|r| r.as_str() == Some("GEOSITE,cn,DIRECT")));
}

#[tokio::test]
async fn stage0_prunes_unreachable_first_hop_and_caches_verified_ip() {
    let pool = load_pool();
    let sub = pool.subscription("s1").unwrap();
    let dead_a = sub.nodes[0].to_node_ref();
    let live_b = sub.nodes[1].to_node_ref();
    let live_c = sub.nodes[2].to_node_ref();
    let us_exit = sub.nodes[3].to_node_ref();

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Split2Tier,
                tier1_sources: vec![
                    RelaySourceItem::Node { node: dead_a.clone() },
                    RelaySourceItem::Node { node: live_b.clone() },
                ],
                tier2_sources: vec![RelaySourceItem::Node { node: live_c.clone() }],
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let p_a_1hop = info.paths.iter().find(|p| p.hops == vec![dead_a.clone()]).unwrap();
    let p_a_c = info
        .paths
        .iter()
        .find(|p| p.hops == vec![dead_a.clone(), live_c.clone()])
        .unwrap();
    let p_b_1hop = info.paths.iter().find(|p| p.hops == vec![live_b.clone()]).unwrap();

    let gw = Arc::new(Stage3MockGateway::default());
    {
        let mut delays = gw.delays.lock().await;
        delays.insert("s1::Live-B".to_owned(), Ok(30));
        delays.insert(p_b_1hop.obj_name.clone(), Ok(90));
    }
    gw.ips
        .lock()
        .await
        .insert(p_a_1hop.obj_name.clone(), "80.174.176.197".to_owned());
    gw.ips
        .lock()
        .await
        .insert(p_b_1hop.obj_name.clone(), "80.174.176.197".to_owned());
    gw.throughputs
        .lock()
        .await
        .insert(p_b_1hop.obj_name.clone(), Err("speed test blocked".to_owned()));

    let progress_log: Arc<Mutex<Vec<ScanProgress>>> = Arc::new(Mutex::new(Vec::new()));
    let log_ref = Arc::clone(&progress_log);
    let report = run_manual_funnel_scan_with_progress(
        info,
        &ProbeSettings::default(),
        gw.as_ref(),
        None,
        CancellationToken::new(),
        move |p| {
            if let Ok(mut list) = log_ref.try_lock() {
                list.push(p);
            }
        },
    )
    .await
    .unwrap();

    let probed = gw.probed_objs.lock().await.clone();
    assert!(!probed.contains(&p_a_1hop.obj_name));
    assert!(!probed.contains(&p_a_c.obj_name));

    let a_c_entry = report.entries.iter().find(|e| e.path_id == p_a_c.path_id).unwrap();
    assert!(a_c_entry.pruned_reason.as_deref().unwrap().contains("不可达"));

    let b_entry = report.entries.iter().find(|e| e.path_id == p_b_1hop.path_id).unwrap();
    assert!(b_entry.throughput_error.as_deref().unwrap().contains("blocked"));
    assert_eq!(report.recommended_path_id.as_deref(), Some(p_b_1hop.path_id.as_str()));

    let stages = progress_log.lock().await.clone();
    assert!(stages.iter().any(|p| p.stage == ScanStage::Precheck));
    assert!(stages.iter().any(|p| p.stage == ScanStage::Done));

    let clock = Arc::new(TzClock {
        unix_secs: AtomicU64::new(1_000_000),
        offset_secs: AtomicI32::new(28_800),
    });
    let engine = ExitGuardEngine::new(Arc::clone(&gw), clock, ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine.verify_exit_ip("exit_us").await.unwrap();
    engine.scan_exit("exit_us", CancellationToken::new()).await.unwrap();
    let count_before_apply = gw.ip_fetch_count.load(Ordering::Relaxed);
    engine.apply_path_override("exit_us", &p_b_1hop.obj_name).await.unwrap();
    assert_eq!(gw.ip_fetch_count.load(Ordering::Relaxed), count_before_apply);
}

#[tokio::test]
async fn scan_cancels_immediately_via_select() {
    let pool = load_pool();
    let sub = pool.subscription("s1").unwrap();
    let live_b = sub.nodes[1].to_node_ref();
    let us_exit = sub.nodes[3].to_node_ref();
    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier1_sources: vec![RelaySourceItem::Node { node: live_b }],
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap().clone();
    let gw = Stage3MockGateway::default();
    *gw.stall_next_delay.lock().await = true;

    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        trigger.cancel();
    });

    let start = std::time::Instant::now();
    let report = run_manual_funnel_scan_with_progress(&info, &ProbeSettings::default(), &gw, None, cancel, |_| {})
        .await
        .unwrap();
    assert!(report.cancelled);
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn l3_timezone_switch_preserves_anchored_time_slot() {
    let mut store = HistoryStore::default();
    let env_fp = compute_env_fingerprint("net-home", "exit-fp");
    // 2026-12-01 04:00:00 UTC => UTC+8 is 12:00 (T1), UTC-5 is 23:00 (T3)
    let unix_ts = 1_796_097_600u64;
    let utc_plus_8 = 8 * 3600;
    let utc_minus_5 = -5 * 3600;

    let slot_initial = store.resolve_slot_for_env(&env_fp, unix_ts, 12, utc_plus_8);
    assert_eq!(slot_initial, TimeSlot::T1);
    store.record_sample_with_offset(
        &env_fp,
        slot_initial,
        Some(utc_plus_8),
        "path_1",
        true,
        30_000,
        80,
        Some("1.2.3.4"),
        unix_ts,
    );

    let slot_after_tz_switch = store.resolve_slot_for_env(&env_fp, unix_ts, 23, utc_minus_5);
    assert_eq!(slot_after_tz_switch, TimeSlot::T1);
}

#[test]
fn partial_pinning_fixed_entry_expands_tails_and_split_mode_rejects_same_pool() {
    let pool = load_pool();
    let sub = pool.subscription("s1").unwrap();
    let dead_a = sub.nodes[0].to_node_ref();
    let live_b = sub.nodes[1].to_node_ref();
    let live_c = sub.nodes[2].to_node_ref();
    let us_exit = sub.nodes[3].to_node_ref();

    let mut exit = ChainExitConfig {
        id: "exit_us".to_owned(),
        display_name: "US".to_owned(),
        exit_node: us_exit,
        board_id: "default".to_owned(),
        direct_to_exit: DirectToExitPolicy::Off,
        paused: false,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Split2Tier,
            tier1_sources: vec![
                RelaySourceItem::Node { node: dead_a.clone() },
                RelaySourceItem::Node { node: live_b.clone() },
            ],
            tier2_sources: vec![RelaySourceItem::Node { node: live_c.clone() }],
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            primary: Some(ManualPathSpec {
                hops: vec![live_b.clone()],
                mode: ManualPathMode::FixedEntry,
            }),
            backups: Vec::new(),
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
    };
    assert!(validate_exit_dag_with_pool(&exit, &pool).is_ok());

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![exit.clone()],
        ..ChainWorkspaceConfig::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    assert!(info.paths.iter().any(|p| p.hops == vec![live_b.clone()]));
    assert!(
        info.paths
            .iter()
            .any(|p| p.hops == vec![live_b.clone(), live_c.clone()])
    );

    // FixedExit (only live_c -> exit) expands both 1-hop [live_c] and 2-hop [tier1 -> live_c].
    let mut fixed_exit_cfg = exit.clone();
    fixed_exit_cfg.manual_route.primary = Some(ManualPathSpec {
        hops: vec![live_c.clone()],
        mode: ManualPathMode::FixedExit,
    });
    assert!(validate_exit_dag_with_pool(&fixed_exit_cfg, &pool).is_ok());
    let ws_exit = ChainWorkspaceConfig {
        chain_exits: vec![fixed_exit_cfg],
        ..ChainWorkspaceConfig::default()
    };
    let compiled_exit = compile_workspace(&ws_exit, &pool, 17899).unwrap();
    let info_exit = compiled_exit.compiled_exits.get("exit_us").unwrap();
    assert!(info_exit.paths.iter().any(|p| p.hops == vec![live_c.clone()]));
    assert!(
        info_exit
            .paths
            .iter()
            .any(|p| p.hops == vec![live_b.clone(), live_c.clone()])
    );

    // FixedSegment (only dead_a -> live_c): entering dead_a must go to live_c, while live_b remains auto candidate.
    let mut seg_cfg = exit.clone();
    seg_cfg.manual_route.primary = Some(ManualPathSpec {
        hops: vec![dead_a.clone(), live_c.clone()],
        mode: ManualPathMode::FixedSegment,
    });
    assert!(validate_exit_dag_with_pool(&seg_cfg, &pool).is_ok());
    let ws_seg = ChainWorkspaceConfig {
        chain_exits: vec![seg_cfg],
        ..ChainWorkspaceConfig::default()
    };
    let compiled_seg = compile_workspace(&ws_seg, &pool, 17899).unwrap();
    let info_seg = compiled_seg.compiled_exits.get("exit_us").unwrap();
    assert!(
        info_seg
            .paths
            .iter()
            .any(|p| p.hops == vec![dead_a.clone(), live_c.clone()])
    );
    assert!(!info_seg.paths.iter().any(|p| p.hops == vec![dead_a.clone()]));
    assert!(info_seg.paths.iter().any(|p| p.hops == vec![live_b.clone()]));

    // Same-pool connection in Split2Tier (dead_a -> live_b where live_b is Tier1-only) must fail validation.
    exit.manual_route.primary = Some(ManualPathSpec {
        hops: vec![dead_a, live_b],
        mode: ManualPathMode::FixedEnds,
    });
    assert!(validate_exit_dag_with_pool(&exit, &pool).is_err());
}

#[test]
fn managed_dns_always_populates_proxy_server_nameserver_for_respect_rules() {
    let dns = chain_outbound::rules::build_managed_dns(&AssetPool::default());
    assert_eq!(dns.get("respect-rules").and_then(Value::as_bool), Some(true));
    let psn = dns
        .get("proxy-server-nameserver")
        .and_then(Value::as_sequence)
        .expect("proxy-server-nameserver must be non-empty when respect-rules is true");
    assert!(!psn.is_empty());
}
