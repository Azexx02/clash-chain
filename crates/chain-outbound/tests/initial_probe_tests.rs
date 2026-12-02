#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, OutboundTarget, ProbeSettings,
    RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::ExitRuntimeState;
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_workspace};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const MIXED_PKG_YAML: &str = r#"
proxies:
  - { name: "a", type: ss, server: shared.relay.example.com, port: 8381, cipher: aes-128-gcm, password: "p1" }
  - { name: "b", type: ss, server: shared.relay.example.com, port: 8382, cipher: aes-128-gcm, password: "p2" }
  - { name: "c", type: ss, server: shared.relay.example.com, port: 8383, cipher: aes-128-gcm, password: "p3" }
  - { name: "d", type: ss, server: shared.relay.example.com, port: 8384, cipher: aes-128-gcm, password: "p4" }
  - { name: "e", type: ss, server: shared.relay.example.com, port: 8385, cipher: aes-128-gcm, password: "p5" }
  - { name: "US-Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct InitialMockGateway {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    selections: Mutex<Vec<(String, String)>>,
    tp_calls: AtomicU64,
}

#[async_trait]
impl MihomoGateway for InitialMockGateway {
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
        let list = self.selections.lock().await;
        Ok(list.iter().rev().find(|(g, _)| g == group_name).map(|(_, t)| t.clone()))
    }

    async fn fetch_exit_ip(&self, _path_obj: &str, _ip_echo_url: &str) -> Result<String, ChainError> {
        Ok("80.174.176.197".to_owned())
    }

    async fn measure_throughput(
        &self,
        _path_obj: &str,
        _url: &str,
        _duration_ms: u64,
        _max_bytes: usize,
    ) -> Result<ThroughputSample, ChainError> {
        self.tp_calls.fetch_add(1, Ordering::Relaxed);
        Ok(ThroughputSample {
            bytes_transferred: 0,
            ttfb_ms: 5,
            elapsed_ms: 10,
            throughput_kbps: 1000,
        })
    }
}

struct MockClock(AtomicU64);

impl Clock for MockClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn uncaps_one_hop_package_and_probes_dormant_canvas_exits_at_startup() {
    let pool = AssetPool::from_raw_yaml([
        ("s_pkg", "PkgSub", MIXED_PKG_YAML),
        (
            "s_node",
            "StandaloneSub",
            "proxies:\n  - { name: \"a\", type: ss, server: shared.relay.example.com, port: 8381, cipher: aes-128-gcm, password: \"p1\" }\n",
        ),
    ])
    .unwrap();
    let pkg_sub = pool.subscription("s_pkg").unwrap();
    let standalone_a = pool.subscription("s_node").unwrap().nodes[0].to_node_ref();
    let node_b = pkg_sub.nodes[1].to_node_ref();
    let node_c = pkg_sub.nodes[2].to_node_ref();
    let node_d = pkg_sub.nodes[3].to_node_ref();
    let node_e = pkg_sub.nodes[4].to_node_ref();
    let exit_node = pkg_sub.nodes[5].to_node_ref();

    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::Direct,
            ..ClientRoutingConfig::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: exit_node.clone(),
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![
                    RelaySourceItem::Node {
                        node: standalone_a.clone(),
                    },
                    RelaySourceItem::Subscription {
                        source_id: "s_pkg".to_owned(),
                        label: "PkgSub".to_owned(),
                        exclude: vec![format!("fp:{}", pkg_sub.nodes[0].fingerprint)],
                        instance_id: None,
                    },
                ],
                max_per_entry: 2,
                max_hops: 1,
                ..RelayPoolConfig::default()
            },
            ..ChainExitConfig::default()
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compilation = compile_workspace(&ws, &pool, 17899).unwrap();
    assert!(compilation.active_exit_ids.is_empty());
    let compiled_info = &compilation.compiled_exits["exit_us"];

    // All of a, b, c, d, e are present despite sharing entry_domain & max_per_entry = 2
    for expected in [&standalone_a, &node_b, &node_c, &node_d, &node_e] {
        assert!(
            compiled_info
                .paths
                .iter()
                .any(|p| p.hops == std::slice::from_ref(expected)),
            "missing 1-hop path for {}",
            expected.display_name
        );
    }

    let gw = Arc::new(InitialMockGateway::default());
    {
        let mut d = gw.delays.lock().await;
        // Omit raw relay_proxy_map ("s_node::a", "s_pkg::d") so we verify 1-hop paths are probed
        // directly via pure-ASCII path.obj_name even when raw proxy names contain '/'.
        for (node, rtt) in [(&standalone_a, 180u32), (&node_b, 220), (&node_d, 45), (&node_e, 140)] {
            if let Some(path) = compiled_info
                .paths
                .iter()
                .find(|p| p.hops == std::slice::from_ref(node))
            {
                d.insert(path.obj_name.clone(), Ok(rtt));
            }
        }
    }

    let engine = Arc::new(ExitGuardEngine::new(
        Arc::clone(&gw),
        Arc::new(MockClock(AtomicU64::new(1_000))),
        ProbeSettings::default(),
    ));
    engine.sync_compilation(&compilation, ProbeSettings::default()).await;
    engine.probe_board_exits_initial(CancellationToken::new()).await;

    let snap = engine.snapshot_telemetry().await;
    let tel = &snap["exit_us"];
    assert_eq!(tel.active_hops, vec!["d".to_owned()]);
    assert_eq!(tel.last_rtt_ms, Some(45));
    assert_eq!(tel.state, ExitRuntimeState::Dormant);
    assert_eq!(gw.tp_calls.load(Ordering::Relaxed), 0);

    let d_path = compiled_info
        .paths
        .iter()
        .find(|p| p.hops == std::slice::from_ref(&node_d))
        .unwrap();
    let sels = gw.selections.lock().await;
    assert_eq!(
        sels.last(),
        Some(&(compiled_info.selector_group.clone(), d_path.obj_name.clone()))
    );
}

#[test]
fn package_forbids_internal_two_hop_but_allows_cross_slot_with_external_node() {
    let distinct_yaml = r#"
proxies:
  - { name: "a", type: ss, server: relay-a.example.com, port: 8381, cipher: aes-128-gcm, password: "p1" }
  - { name: "b", type: ss, server: relay-b.example.com, port: 8382, cipher: aes-128-gcm, password: "p2" }
  - { name: "c", type: ss, server: relay-c.example.com, port: 8383, cipher: aes-128-gcm, password: "p3" }
  - { name: "d", type: ss, server: relay-d.example.com, port: 8384, cipher: aes-128-gcm, password: "p4" }
  - { name: "US-Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", distinct_yaml)]).unwrap();
    let s1 = pool.subscription("s1").unwrap();
    let a = s1.nodes[0].to_node_ref();
    let b = s1.nodes[1].to_node_ref();
    let c = s1.nodes[2].to_node_ref();
    let d = s1.nodes[3].to_node_ref();
    let exit_node = s1.nodes[4].to_node_ref();

    // Case 1: Only a single package Pkg(a, b, c, d) -> NO 2-hop paths allowed inside the package.
    let pkg_only = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_pkg".to_owned(),
            display_name: "PkgOnly".to_owned(),
            exit_node: exit_node.clone(),
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: vec![],
                    instance_id: None,
                }],
                max_hops: 2,
                ..RelayPoolConfig::default()
            },
            ..ChainExitConfig::default()
        }],
        ..ChainWorkspaceConfig::default()
    };
    let out_pkg = compile_workspace(&pkg_only, &pool, 17899).unwrap();
    assert!(
        out_pkg.compiled_exits["exit_pkg"]
            .paths
            .iter()
            .all(|p| p.hops.len() <= 1),
        "single package must never produce 2-hop internal paths"
    );

    // Case 2: External a + b + c + Pkg(a..d) -> external b -> d allowed, while b -> b forbidden.
    let mixed = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_mix".to_owned(),
            display_name: "Mixed".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![
                    RelaySourceItem::Node { node: a },
                    RelaySourceItem::Node { node: b.clone() },
                    RelaySourceItem::Node { node: c },
                    RelaySourceItem::Subscription {
                        source_id: "s1".to_owned(),
                        label: "Sub1".to_owned(),
                        exclude: vec![],
                        instance_id: None,
                    },
                ],
                max_per_entry: 0,
                max_hops: 2,
                ..RelayPoolConfig::default()
            },
            ..ChainExitConfig::default()
        }],
        ..ChainWorkspaceConfig::default()
    };
    let out_mix = compile_workspace(&mixed, &pool, 17899).unwrap();
    let paths = &out_mix.compiled_exits["exit_mix"].paths;
    assert!(
        paths.iter().any(|p| p.hops == vec![b.clone(), d.clone()]),
        "standalone b -> pkg d across separate canvas slots must be allowed"
    );
    assert!(
        !paths.iter().any(|p| p.hops == vec![b.clone(), b.clone()]),
        "b -> b must never be emitted"
    );
}

#[tokio::test]
async fn deprioritizes_loopback_nodes_and_probes_two_exits_concurrently() {
    let sub_yaml = r#"
proxies:
  - { name: "剩余流量: 7.05 GB", type: ss, server: 127.0.0.1, port: 1234, cipher: aes-128-gcm, password: "p0" }
  - { name: "a", type: ss, server: relay-a.example.com, port: 8381, cipher: aes-128-gcm, password: "p1" }
  - { name: "d", type: ss, server: relay-d.example.com, port: 8384, cipher: aes-128-gcm, password: "p4" }
  - { name: "Exit-1", type: socks5, server: 198.51.100.1, port: 1080, username: u1, password: p1 }
  - { name: "Exit-2", type: socks5, server: 198.51.100.2, port: 1080, username: u2, password: p2 }
"#;
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", sub_yaml)]).unwrap();
    let s1 = pool.subscription("s1").unwrap();
    let make_exit = |id: &str, idx: usize| ChainExitConfig {
        id: id.to_owned(),
        display_name: id.to_owned(),
        exit_node: s1.nodes[idx].to_node_ref(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![RelaySourceItem::Subscription {
                source_id: "s1".to_owned(),
                label: "Sub1".to_owned(),
                exclude: vec![],
                instance_id: None,
            }],
            max_hops: 1,
            ..RelayPoolConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let ws = ChainWorkspaceConfig {
        chain_exits: vec![make_exit("exit_1", 3), make_exit("exit_2", 4)],
        ..ChainWorkspaceConfig::default()
    };
    let compilation = compile_workspace(&ws, &pool, 17899).unwrap();
    let gw = Arc::new(InitialMockGateway::default());
    {
        let mut delays = gw.delays.lock().await;
        for exit_id in ["exit_1", "exit_2"] {
            let paths = &compilation.compiled_exits[exit_id].paths;
            assert_ne!(paths[0].entry_domain, "127.0.0.1");
            assert!(paths.iter().any(|p| p.entry_domain == "127.0.0.1"));
            for p in paths {
                let rtt = match p.hops.first().map(|h| h.display_name.as_str()) {
                    Some("剩余流量: 7.05 GB") => 1,
                    Some("a") => 180,
                    Some("d") => 45,
                    _ => continue,
                };
                delays.insert(p.obj_name.clone(), Ok(rtt));
            }
        }
    }
    let engine = ExitGuardEngine::new(gw, Arc::new(MockClock(AtomicU64::new(2_000))), ProbeSettings::default());
    engine.sync_compilation(&compilation, ProbeSettings::default()).await;
    engine.probe_board_exits_initial(CancellationToken::new()).await;
    let snap = engine.snapshot_telemetry().await;
    assert_eq!(snap["exit_1"].active_hops, vec!["d".to_owned()]);
    assert_eq!(snap["exit_2"].active_hops, vec!["d".to_owned()]);
}
