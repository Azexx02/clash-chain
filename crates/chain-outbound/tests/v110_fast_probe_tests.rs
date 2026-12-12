use async_trait::async_trait;
use chain_outbound::{
    AssetPool, ChainError, ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, Clock, CompilePathHints,
    DirectToExitPolicy, ExitGuardEngine, ManualRouteConfig, MihomoGateway, OutboundTarget, PassivePathTraffic,
    PathOrigin, RelayPoolConfig, RelaySourceItem, RelayTierMode, SubscriptionAsset, ThroughputSample,
    compile_workspace_with_hints, compute_route_utility, overlay_compiled_mapping, run_manual_funnel_scan,
};
use serde_yaml_ng::{Mapping, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct ProbeMockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    ips: Mutex<HashMap<String, String>>,
    throughputs: Mutex<HashMap<String, ThroughputSample>>,
    selected: Mutex<HashMap<String, String>>,
    traffic: Mutex<HashMap<String, PassivePathTraffic>>,
    probed: Mutex<Vec<String>>,
    ip_calls: AtomicUsize,
    tp_calls: AtomicUsize,
}

#[async_trait]
impl MihomoGateway for ProbeMockGateway {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        self.probed.lock().await.push(obj_name.to_owned());
        match self.delays.lock().await.get(obj_name) {
            Some(Ok(rtt)) => Ok(*rtt),
            Some(Err(msg)) => Err(ChainError::MihomoGateway {
                operation: "delay_proxy".to_owned(),
                detail: msg.clone(),
            }),
            None => Ok(60),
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
        self.ip_calls.fetch_add(1, Ordering::Relaxed);
        self.ips
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: "missing ip".to_owned(),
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
        Ok(self
            .throughputs
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .unwrap_or(ThroughputSample {
                bytes_transferred: 128 * 1024,
                ttfb_ms: 60,
                elapsed_ms: 450,
                throughput_kbps: 15_000,
            }))
    }

    async fn observe_path_traffic(&self, path_obj: &str) -> Option<PassivePathTraffic> {
        self.traffic.lock().await.get(path_obj).cloned()
    }
}

struct TestClock(AtomicU64);

impl Clock for TestClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn node_map(name: &str, server: &str, port: u16) -> Mapping {
    let mut m = Mapping::new();
    m.insert(Value::from("name"), Value::from(name));
    m.insert(Value::from("type"), Value::from("ss"));
    m.insert(Value::from("server"), Value::from(server));
    m.insert(Value::from("port"), Value::from(port));
    m
}

fn sub_item(source_id: &str, label: &str) -> RelaySourceItem {
    RelaySourceItem::Subscription {
        source_id: source_id.to_owned(),
        label: label.to_owned(),
        exclude: Vec::new(),
        instance_id: None,
    }
}

fn sub_asset(id: &str, label: &str, proxies: Vec<Mapping>) -> SubscriptionAsset {
    let mut m = Mapping::new();
    m.insert(
        Value::from("proxies"),
        Value::Sequence(proxies.into_iter().map(Value::Mapping).collect()),
    );
    SubscriptionAsset::from_mapping(id.to_owned(), label.to_owned(), &m)
}

fn build_large_relay_pool() -> (AssetPool, ChainWorkspaceConfig) {
    let mut relays = Vec::new();
    for i in 0..8 {
        relays.push(node_map(
            &format!("HK-BadCluster-{i}"),
            "bad-cluster.example.com",
            443 + i,
        ));
    }
    for i in 0..5 {
        relays.push(node_map(&format!("JP-FastCluster-{i}"), "jp-fast.example.com", 443 + i));
    }
    relays.push(node_map("US-Exit", "us-exit.example.com", 443));

    let pool = AssetPool::from_subscriptions(vec![sub_asset("s1", "MainPool", relays)]);
    let exit_ref = pool.subscription("s1").unwrap().nodes.last().unwrap().to_node_ref();

    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_us".to_owned(),
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: exit_ref,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![sub_item("s1", "MainPool")],
                max_per_entry: 16,
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };
    (pool, ws)
}

#[test]
fn composite_utility_balances_ttfb_and_multi_slot_listeners() {
    let slow_ttfb_high_bw = compute_route_utility(25_000, 1_100, 1.0, 1);
    let snappy_balanced = compute_route_utility(20_000, 80, 1.0, 1);
    assert!(snappy_balanced > slow_ttfb_high_bw);

    let one_hop = compute_route_utility(20_000, 80, 1.0, 1);
    let two_hop = compute_route_utility(20_000, 80, 1.0, 2);
    assert!(one_hop > two_hop);

    let (pool, ws) = build_large_relay_pool();
    let compiled =
        compile_workspace_with_hints(&ws, &pool, &[17899, 17900, 17901, 17902], &CompilePathHints::default()).unwrap();
    let mut base = Mapping::new();
    base.insert(
        Value::from("listeners"),
        Value::Sequence(vec![Value::Mapping(node_map("_co_probe_in_stale", "127.0.0.1", 19000))]),
    );
    overlay_compiled_mapping(&mut base, &compiled.config, false);
    let listeners = base.get(Value::from("listeners")).unwrap().as_sequence().unwrap();
    let names: Vec<&str> = listeners
        .iter()
        .filter_map(|v| v.as_mapping()?.get(Value::from("name"))?.as_str())
        .collect();
    assert_eq!(
        names,
        vec!["_co_probe_in", "_co_probe_in_1", "_co_probe_in_2", "_co_probe_in_3"]
    );
}

#[test]
fn smart_2hop_hints_prioritize_low_ingress_and_exit_region_relays() {
    let pool = AssetPool::from_subscriptions(vec![
        sub_asset(
            "s1",
            "Ingress",
            vec![
                node_map("DE-HighRtt-0", "de.example.com", 443),
                node_map("HK-Entry-0", "hk.example.com", 443),
            ],
        ),
        sub_asset(
            "s2",
            "Tail",
            vec![node_map("LA-ExitNear-0", "us-west.example.com", 443)],
        ),
        sub_asset("s3", "Exit", vec![node_map("US-Core-Exit", "us-la.example.com", 443)]),
    ]);
    let nodes1 = &pool.subscription("s1").unwrap().nodes;
    let mut hints = CompilePathHints::default();
    hints
        .relay_ingress_rtt_ms
        .insert(("s1".to_owned(), nodes1[1].fingerprint.clone()), 18);
    hints
        .relay_ingress_rtt_ms
        .insert(("s1".to_owned(), nodes1[0].fingerprint.clone()), 260);
    let us_exit = pool.subscription("s3").unwrap().nodes[0].to_node_ref();

    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "ex".to_owned(),
            },
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "ex".to_owned(),
            display_name: "US-LA".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![sub_item("s1", "Ingress"), sub_item("s2", "Tail")],
                max_per_entry: 4,
                ..RelayPoolConfig::default()
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace_with_hints(&ws, &pool, &[17899], &hints).unwrap();
    let first_2hop = compiled.compiled_exits["ex"]
        .paths
        .iter()
        .find(|p| p.origin == PathOrigin::Auto2Hop)
        .unwrap();
    assert_eq!(first_2hop.hops[0].display_name, "HK-Entry-0");
}

#[tokio::test]
async fn double_scout_pruning_cached_apply_and_passive_stall_wakeup() {
    let (pool, ws) = build_large_relay_pool();
    let compiled =
        compile_workspace_with_hints(&ws, &pool, &[17899, 17900, 17901, 17902], &CompilePathHints::default()).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();

    let gw = Arc::new(ProbeMockGateway::default());
    let (mut ips, mut delays, mut tps) = (gw.ips.lock().await, gw.delays.lock().await, gw.throughputs.lock().await);
    for p in &info.paths {
        ips.insert(p.obj_name.clone(), "88.77.66.55".to_owned());
        if p.entry_domain == "bad-cluster.example.com" {
            delays.insert(p.obj_name.clone(), Err("dead cluster".to_owned()));
        } else {
            delays.insert(p.obj_name.clone(), Ok(35));
            tps.insert(
                p.obj_name.clone(),
                ThroughputSample {
                    bytes_transferred: 200_000,
                    ttfb_ms: 40,
                    elapsed_ms: 400,
                    throughput_kbps: 22_000,
                },
            );
        }
    }
    drop((ips, delays, tps));

    let report = run_manual_funnel_scan(
        info,
        &ws.probe,
        gw.as_ref(),
        Some("88.77.66.55"),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(!report.cancelled);
    assert!(report.recommended_path_id.is_some());
    let is_bad_1hop = |obj: &String| {
        info.paths
            .iter()
            .any(|p| &p.obj_name == obj && p.entry_domain == "bad-cluster.example.com" && p.hops.len() == 1)
    };
    assert_eq!(gw.probed.lock().await.iter().filter(|o| is_bad_1hop(o)).count(), 2);

    // Cached apply_path_override hits IP + RTT caches with zero extra network calls.
    let clock = Arc::new(TestClock(AtomicU64::new(5_000)));
    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ws.probe.clone());
    engine.sync_compilation(&compiled, ws.probe.clone()).await;
    engine.probe_board_exits_initial(CancellationToken::new()).await;
    let calls_before = gw.ip_calls.load(Ordering::Relaxed);
    let target_obj = &info
        .paths
        .iter()
        .find(|p| p.entry_domain == "jp-fast.example.com")
        .unwrap()
        .obj_name;
    engine.apply_path_override("exit_us", target_obj).await.unwrap();
    assert_eq!(gw.ip_calls.load(Ordering::Relaxed), calls_before);

    // Degraded RTT + passive stall breaks ranker backoff immediately.
    engine.rank_tick_exit("exit_us").await.unwrap();
    assert!(!engine.needs_immediate_rank("exit_us").await);
    let active_obj = engine.snapshot_telemetry().await["exit_us"]
        .active_path_obj
        .clone()
        .unwrap();
    gw.delays.lock().await.insert(active_obj.clone(), Ok(450));
    gw.traffic.lock().await.insert(
        active_obj.clone(),
        PassivePathTraffic {
            active_connections: 2,
            total_download_bytes: 0,
            total_upload_bytes: 4_096,
            stalled_connections: 2,
        },
    );
    engine.tick_exit("exit_us").await.unwrap();
    assert!(engine.needs_immediate_rank("exit_us").await);
}
