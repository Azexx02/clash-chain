use async_trait::async_trait;
use chain_outbound::{
    AssetPool, ChainError, ChainExitConfig, ChainWorkspaceConfig, Clock, DirectToExitPolicy, ExitGuardEngine,
    ExitRuntimeState, HistoryStore, ManualRouteConfig, MihomoGateway, PathOrigin, ProbeSettings, RelayPoolConfig,
    RelaySourceItem, ScanProgress, ScanStage, SubscriptionAsset, ThroughputSample, TimeSlot, compile_workspace,
    compute_env_fingerprint, run_manual_funnel_scan_with_progress,
};
use serde_yaml_ng::Mapping;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

struct MockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    probed: Mutex<Vec<String>>,
    selected: Mutex<HashMap<String, String>>,
    ips: Mutex<HashMap<String, String>>,
}

impl MockGateway {
    fn new() -> Self {
        Self {
            delays: Mutex::new(HashMap::new()),
            probed: Mutex::new(Vec::new()),
            selected: Mutex::new(HashMap::new()),
            ips: Mutex::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl MihomoGateway for MockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.probed.lock().await.push(obj_name.to_owned());
        let map = self.delays.lock().await;
        match map.get(obj_name) {
            Some(Ok(rtt)) => Ok(*rtt),
            Some(Err(msg)) => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: msg.clone(),
            }),
            None => Ok(50),
        }
    }

    async fn select_group_proxy(&self, group_name: &str, target_obj: &str) -> Result<(), ChainError> {
        self.selected
            .lock()
            .await
            .insert(group_name.to_owned(), target_obj.to_owned());
        Ok(())
    }

    async fn get_group_selected(&self, group_name: &str) -> Result<Option<String>, ChainError> {
        Ok(self.selected.lock().await.get(group_name).cloned())
    }

    async fn fetch_exit_ip(&self, path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        self.ips
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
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
            bytes_transferred: 64 * 1024,
            ttfb_ms: 40,
            elapsed_ms: 400,
            throughput_kbps: 12_000,
        })
    }
}

struct MockClock {
    unix: AtomicU64,
    hour: AtomicU64,
    offset: AtomicI32,
}

impl Clock for MockClock {
    fn now_unix_secs(&self) -> u64 {
        self.unix.load(Ordering::Relaxed)
    }

    fn local_hour(&self) -> u8 {
        u8::try_from(self.hour.load(Ordering::Relaxed)).unwrap_or(0)
    }

    fn utc_offset_secs(&self) -> i32 {
        self.offset.load(Ordering::Relaxed)
    }
}

fn load_pool() -> AssetPool {
    let yaml = r"
proxies:
  - { name: R-A, type: ss, server: 1.1.1.1, port: 443, cipher: aes-128-gcm, password: p }
  - { name: R-B, type: ss, server: 2.2.2.2, port: 443, cipher: aes-128-gcm, password: p }
  - { name: Exit-US, type: socks5, server: 80.174.176.197, port: 1080 }
";
    let mapping: Mapping = serde_yaml_ng::from_str(yaml).unwrap();
    AssetPool::from_subscriptions(vec![SubscriptionAsset::from_mapping(
        "s1".to_owned(),
        "S1".to_owned(),
        &mapping,
    )])
}

#[test]
fn l3_network_timezone_anchor_persists_across_new_exits() {
    let mut store = HistoryStore::default();
    let env_exit1 = compute_env_fingerprint("net-office", "exit-fp-1");
    let env_exit2 = compute_env_fingerprint("net-office", "exit-fp-2");
    // 2026-12-01 04:00:00 UTC => UTC+8 is 12:00 (T1), UTC-5 is 23:00 (T3)
    let unix_ts = 1_796_097_600u64;
    let utc_plus_8 = 8 * 3600;
    let utc_minus_5 = -5 * 3600;

    let anchored = store.anchor_network_offset("net-office", utc_plus_8);
    store.record_sample_with_offset(
        &env_exit1,
        TimeSlot::T1,
        Some(anchored),
        "p1",
        true,
        20_000,
        60,
        Some("1.2.3.4"),
        unix_ts,
    );

    // Switch OS timezone to UTC-5 while remaining on net-office: both exit1 and a brand-new exit2 resolve T1!
    assert_eq!(
        store.resolve_slot_for_network("net-office", &env_exit1, unix_ts, 23, utc_minus_5),
        TimeSlot::T1
    );
    assert_eq!(
        store.resolve_slot_for_network("net-office", &env_exit2, unix_ts, 23, utc_minus_5),
        TimeSlot::T1
    );
}

#[tokio::test]
async fn stage0_precheck_skipped_when_single_package_1hop_only_has_no_shared_first_hops() {
    let pool = load_pool();
    let sub = pool.subscription("s1").unwrap();
    let us_exit = sub.nodes[2].to_node_ref();

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                max_hops: 1,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    instance_id: Some("inst_s1".to_owned()),
                    source_id: "s1".to_owned(),
                    label: "S1".to_owned(),
                    exclude: Vec::new(),
                }],
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    assert_eq!(info.paths.len(), 2);

    let gw = Arc::new(MockGateway::new());
    let stages: Arc<Mutex<Vec<ScanStage>>> = Arc::new(Mutex::new(Vec::new()));
    let stages_ref = Arc::clone(&stages);

    let report = run_manual_funnel_scan_with_progress(
        info,
        &ProbeSettings::default(),
        gw.as_ref(),
        None,
        CancellationToken::new(),
        move |p: ScanProgress| {
            if let Ok(mut list) = stages_ref.try_lock() {
                list.push(p.stage);
            }
        },
    )
    .await
    .unwrap();

    assert_eq!(report.entries.len(), 2);
    assert!(!stages.lock().await.contains(&ScanStage::Precheck));
    let probed = gw.probed.lock().await.clone();
    assert!(!probed.iter().any(|name| name.starts_with("s1::")));
}

#[tokio::test]
async fn apply_scanned_auto_path_stays_auto_steady_without_warning_message() {
    let pool = load_pool();
    let sub = pool.subscription("s1").unwrap();
    let r_a = sub.nodes[0].to_node_ref();
    let us_exit = sub.nodes[2].to_node_ref();

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                max_hops: 1,
                tier1_sources: vec![RelaySourceItem::Node { node: r_a }],
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    assert_eq!(compiled.config["find-process-mode"].as_str(), Some("always"));
    let path_obj = compiled.compiled_exits["exit_us"].paths[0].obj_name.clone();
    let gw = Arc::new(MockGateway::new());
    let clock = Arc::new(MockClock {
        unix: AtomicU64::new(1_796_097_600),
        hour: AtomicU64::new(12),
        offset: AtomicI32::new(8 * 3600),
    });
    let engine = ExitGuardEngine::new(gw, clock, ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;

    engine.apply_path_override("exit_us", &path_obj).await.unwrap();
    let snap = engine.snapshot_telemetry().await;
    let tel = &snap["exit_us"];
    assert_eq!(tel.active_origin, Some(PathOrigin::Auto1Hop));
    assert!(matches!(tel.state, ExitRuntimeState::AutoSteady { .. }));
    assert_eq!(tel.message, None);
}

#[test]
fn overlay_compiled_mapping_preserves_custom_dns_and_syncs_ipv6() {
    let mut base: Mapping = serde_yaml_ng::from_str(
        "ipv6: true\ndns:\n  enable: true\n  enhanced-mode: redir-host\n  respect-rules: true\n  nameserver: [9.9.9.9]\n",
    )
    .unwrap();
    let compiled: Mapping = serde_yaml_ng::from_str(
        "mode: rule\nfind-process-mode: always\ndns:\n  enable: true\n  ipv6: false\n  nameserver: [1.1.1.1]\n",
    )
    .unwrap();

    // When custom DNS override is active, keep custom nameservers and auto-fill proxy-server-nameserver.
    let mut custom_base = base.clone();
    chain_outbound::overlay_compiled_mapping(&mut custom_base, &compiled, true);
    let custom_dns = custom_base["dns"].as_mapping().unwrap();
    assert_eq!(custom_dns["nameserver"][0].as_str(), Some("9.9.9.9"));
    assert!(custom_dns.contains_key("proxy-server-nameserver"));
    assert_eq!(custom_base["find-process-mode"].as_str(), Some("always"));

    // When managed DNS is used, sync dns.ipv6 with base ipv6 setting.
    chain_outbound::overlay_compiled_mapping(&mut base, &compiled, false);
    let managed_dns = base["dns"].as_mapping().unwrap();
    assert_eq!(managed_dns["nameserver"][0].as_str(), Some("1.1.1.1"));
    assert_eq!(managed_dns["ipv6"].as_bool(), Some(true));
}
