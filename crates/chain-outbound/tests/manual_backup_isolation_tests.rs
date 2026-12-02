#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, DirectToExitPolicy, GraphEndpoint, ManualEdgePriority,
    ManualGraphEdge, ManualRouteConfig, OutboundTarget, ProbeSettings, RelayPoolConfig, RelaySourceItem, RelayTierMode,
    RoutingMode, WorkbenchBoard,
};
use chain_outbound::{AssetPool, ChainError, PathOrigin, ThroughputSample, compile_workspace};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;

const YAML: &str = r#"
proxies:
  - { name: "R1", type: ss, server: r1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "R2", type: ss, server: r2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "R3-Auto", type: ss, server: r3.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
  - { name: "Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

#[derive(Default)]
struct MockGw {
    delays: Mutex<HashMap<String, Result<u32, String>>>,
    tps: Mutex<HashMap<String, ThroughputSample>>,
    ips: Mutex<HashMap<String, String>>,
    probed_objs: Mutex<Vec<String>>,
}

#[async_trait]
impl MihomoGateway for MockGw {
    async fn delay_proxy(&self, obj_name: &str, _url: &str, _timeout_ms: u32) -> Result<u32, ChainError> {
        match self.delays.lock().await.get(obj_name) {
            Some(Ok(r)) => Ok(*r),
            _ => Err(ChainError::MihomoGateway {
                operation: "delay".to_owned(),
                detail: "down".to_owned(),
            }),
        }
    }

    async fn select_group_proxy(&self, _group: &str, _target: &str) -> Result<(), ChainError> {
        Ok(())
    }

    async fn get_group_selected(&self, _group: &str) -> Result<Option<String>, ChainError> {
        Ok(None)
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
        self.probed_objs.lock().await.push(path_obj.to_owned());
        self.tps
            .lock()
            .await
            .get(path_obj)
            .cloned()
            .ok_or_else(|| ChainError::IpProbe {
                detail: "no tp".to_owned(),
            })
    }
}

struct StubClock(AtomicU64);
impl Clock for StubClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn ranker_shortlists_only_healthy_manual_backup_paths_over_auto_pool() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", YAML)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    let r1 = sub.nodes[0].to_node_ref();
    let r2 = sub.nodes[1].to_node_ref();
    let r3 = sub.nodes[2].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();

    let ws = ChainWorkspaceConfig {
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_custom".to_owned(),
            },
            ..Default::default()
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_custom".to_owned(),
            display_name: "Custom".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![
                    RelaySourceItem::Node { node: r1.clone() },
                    RelaySourceItem::Node { node: r2.clone() },
                    RelaySourceItem::Node { node: r3 },
                ],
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
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_custom"];
    assert!(info.paths.iter().any(|p| p.origin == PathOrigin::Auto1Hop));

    let gw = Arc::new(MockGw::default());
    let clock = Arc::new(StubClock(AtomicU64::new(1000)));
    for path in &info.paths {
        gw.delays.lock().await.insert(path.obj_name.clone(), Ok(40));
        gw.ips
            .lock()
            .await
            .insert(path.obj_name.clone(), "80.174.176.197".to_owned());
        let kbps = if path.origin == PathOrigin::Auto1Hop {
            99_000
        } else {
            10_000
        };
        gw.tps.lock().await.insert(
            path.obj_name.clone(),
            ThroughputSample {
                ttfb_ms: 40,
                throughput_kbps: kbps,
                bytes_transferred: 100_000,
                elapsed_ms: 100,
            },
        );
    }

    let engine = ExitGuardEngine::new(Arc::clone(&gw), Arc::clone(&clock), ProbeSettings::default());
    engine.sync_compilation(&compiled, ProbeSettings::default()).await;
    engine.rank_tick_exit("exit_custom").await.unwrap();

    let probed = gw.probed_objs.lock().await.clone();
    assert_eq!(probed.len(), 2);
    for auto_path in info.paths.iter().filter(|p| p.origin != PathOrigin::ManualBackup) {
        assert!(!probed.contains(&auto_path.obj_name));
    }
}

#[test]
fn multi_instance_package_compiles_two_hop_and_board_syncs_shared_edges() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", YAML)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    let r1 = sub.nodes[0].to_node_ref();
    let r2 = sub.nodes[1].to_node_ref();
    let r3 = sub.nodes[2].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();

    let board = WorkbenchBoard {
        id: "default".to_owned(),
        name: "Default".to_owned(),
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![
                RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: vec![format!("fp:{}", r2.fingerprint), format!("fp:{}", r3.fingerprint)],
                    instance_id: None,
                },
                RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: vec![format!("fp:{}", r1.fingerprint), format!("fp:{}", r3.fingerprint)],
                    instance_id: Some("2".to_owned()),
                },
            ],
            ..RelayPoolConfig::default()
        },
        shared_edges: vec![
            ManualGraphEdge {
                id: "s1".to_owned(),
                from: GraphEndpoint::Local,
                to: GraphEndpoint::Subscription {
                    source_id: "s1".to_owned(),
                    instance_id: None,
                },
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Backup,
            },
            ManualGraphEdge {
                id: "s2".to_owned(),
                from: GraphEndpoint::Subscription {
                    source_id: "s1".to_owned(),
                    instance_id: None,
                },
                to: GraphEndpoint::Subscription {
                    source_id: "s1".to_owned(),
                    instance_id: Some("2".to_owned()),
                },
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Backup,
            },
        ],
    };

    let mut exit = ChainExitConfig {
        id: "exit_m".to_owned(),
        display_name: "M".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        manual_route: ManualRouteConfig {
            edges: vec![ManualGraphEdge {
                id: "ex1".to_owned(),
                from: GraphEndpoint::Node { node: r2.clone() },
                to: GraphEndpoint::Exit,
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Backup,
            }],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    board.sync_to_exit(&mut exit);
    assert_eq!(exit.manual_route.edges.len(), 3);

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![exit],
        boards: vec![board],
        ..ChainWorkspaceConfig::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = &compiled.compiled_exits["exit_m"];
    assert!(info.paths.iter().any(|p| p.hops == vec![r1.clone(), r2.clone()]));
    assert!(!info.paths.iter().any(|p| p.hops.iter().any(|h| h == &r3)));
}
