#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use chain_outbound::guard::{Clock, ExitGuardEngine, MihomoGateway};
use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, DirectToExitPolicy,
    FailPolicy, Layer1Claim, Layer2Engine, ManualPathSpec, ManualRouteConfig, OutboundTarget, ProbeSettings,
    RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::ExitRuntimeState;
use chain_outbound::{AssetPool, ChainError, ThroughputSample, compile_workspace, run_manual_funnel_scan};
use serde_yaml_ng::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const PRIMARY_YAML: &str = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "SG-02", type: ss, server: sg2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
proxy-groups:
  - { name: "Streaming", type: select, proxies: ["HK-01", "SG-02"] }
  - { name: "AutoBest", type: url-test, include-all: true, url: "http://www.gstatic.com/generate_204", interval: 300 }
  - { name: "FallbackRoot", type: fallback, proxies: ["AutoBest"] }
dns:
  enable: true
  enhanced-mode: fake-ip
rules:
  - DOMAIN-SUFFIX,netflix.com,Streaming
  - MATCH,AutoBest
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

#[test]
fn mode2b_preserves_primary_names_isolates_include_all_and_wraps_match() {
    let pool = AssetPool::from_raw_yaml([("p1", "Primary", PRIMARY_YAML), ("s2", "Aux", AUX_YAML)]).unwrap();
    let exit_node = pool.subscription("s2").unwrap().nodes[0].to_node_ref();
    let primary_hk = pool.subscription("p1").unwrap().nodes[0].to_node_ref();

    let workspace = ChainWorkspaceConfig {
        version: 1,
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            layer1_claims: vec![Layer1Claim {
                id: "lock_stream".to_owned(),
                name: "ForceStatic".to_owned(),
                enabled: true,
                match_rule: ClaimMatch::Domain("corp.internal".to_owned()),
                target: ClaimTarget::ChainExit {
                    exit_id: "exit_us".to_owned(),
                },
                fail_policy: FailPolicy::FailClosed,
            }],
            layer2_engine: Layer2Engine::PrimarySubscription {
                primary_source_id: "p1".to_owned(),
            },
            default_outbound: OutboundTarget::PrimaryGroup {
                group_name: "Streaming".to_owned(),
            },
            global_outbound: OutboundTarget::ChainExit {
                exit_id: "exit_us".to_owned(),
            },
        },
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US-Office".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::FallbackOnly,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Node { node: primary_hk }],
                tier2_sources: Vec::new(),
                exclude: Vec::new(),
                max_per_entry: 2,
            },
            manual_route: ManualRouteConfig::default(),
        }],
        probe: ProbeSettings::default(),
    };

    let compiled = compile_workspace(&workspace, &pool, 17899).unwrap();
    assert_eq!(compiled.primary_select_groups, vec!["Streaming".to_owned()]);

    let proxy_names: Vec<&str> = compiled
        .config
        .get("proxies")
        .and_then(Value::as_sequence)
        .unwrap()
        .iter()
        .filter_map(|v| v.get("name").and_then(Value::as_str))
        .collect();
    // Primary HK-01 preserves exact name while Aux HK-01 gets namespaced to avoid collision.
    assert!(proxy_names.contains(&"HK-01"));
    assert!(proxy_names.contains(&"s2::HK-01"));

    let groups = compiled
        .config
        .get("proxy-groups")
        .and_then(Value::as_sequence)
        .unwrap();
    let streaming = groups
        .iter()
        .find(|g| g.get("name").and_then(Value::as_str) == Some("Streaming"))
        .unwrap();
    let streaming_proxies: Vec<&str> = streaming
        .get("proxies")
        .and_then(Value::as_sequence)
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(streaming_proxies.first().copied(), Some("_co.exit_us.sel"));

    let autogroup = groups
        .iter()
        .find(|g| g.get("name").and_then(Value::as_str) == Some("AutoBest"))
        .unwrap();
    assert_eq!(autogroup.get("exclude-filter").and_then(Value::as_str), Some("^_co\\."));

    let rules: Vec<&str> = compiled
        .config
        .get("rules")
        .and_then(Value::as_sequence)
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(rules.contains(&"DOMAIN-SUFFIX,corp.internal,_co.exit_us.sel"));
    assert!(rules.contains(&"DOMAIN-SUFFIX,netflix.com,Streaming"));
    assert_eq!(rules.last().copied(), Some("MATCH,_co.default_outbound"));
}

#[tokio::test]
async fn funnel_scan_prunes_detour_and_admits_bridge_bypass() {
    let pool = AssetPool::from_raw_yaml([("p1", "Primary", PRIMARY_YAML), ("s2", "Aux", AUX_YAML)]).unwrap();
    let hk = pool.subscription("p1").unwrap().nodes[0].to_node_ref();
    let sg = pool.subscription("p1").unwrap().nodes[1].to_node_ref();
    let exit_node = pool.subscription("s2").unwrap().nodes[0].to_node_ref();

    let workspace = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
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
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };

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
        delays.insert(p_hk_only.obj_name.clone(), Ok(100));
        // Direct SG -> Exit fails (timeout), while SG -> HK -> Exit succeeds at 220ms (bridge bypass).
        delays.insert(p_sg_only.obj_name.clone(), Err("timeout".to_owned()));
        delays.insert(p_hk_sg.obj_name.clone(), Ok(400)); // +300ms detour over HK(100) -> pruned!
        delays.insert(p_sg_hk.obj_name.clone(), Ok(220));
    }
    gw.throughputs.lock().await.insert(
        p_sg_hk.obj_name.clone(),
        ThroughputSample {
            ttfb_ms: 90,
            throughput_kbps: 45_000,
            bytes_transferred: 512_000,
            elapsed_ms: 150,
        },
    );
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
    let pool = AssetPool::from_raw_yaml([("p1", "Primary", PRIMARY_YAML), ("s2", "Aux", AUX_YAML)]).unwrap();
    let hk = pool.subscription("p1").unwrap().nodes[0].to_node_ref();
    let sg = pool.subscription("p1").unwrap().nodes[1].to_node_ref();
    let exit_node = pool.subscription("s2").unwrap().nodes[0].to_node_ref();

    let workspace = ChainWorkspaceConfig {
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
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig::default(),
            manual_route: ManualRouteConfig {
                primary: Some(ManualPathSpec { hops: vec![hk.clone()] }),
                backups: vec![ManualPathSpec { hops: vec![sg.clone()] }],
                strict_manual_only: true,
            },
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&workspace, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();
    let primary_obj = info.paths[0].obj_name.clone();
    let backup_obj = info.paths[1].obj_name.clone();

    let gw = Arc::new(L1MockGateway::default());
    let clock = Arc::new(MockClock(AtomicU64::new(1_000)));
    gw.ips
        .lock()
        .await
        .insert(primary_obj.clone(), "80.174.176.197".to_owned());
    gw.ips
        .lock()
        .await
        .insert(backup_obj.clone(), "80.174.176.197".to_owned());
    {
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

    // Restore primary and advance past 300s path breaker + 600s failback cooldown.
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
