#![allow(clippy::unwrap_used, clippy::expect_used)]

use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, DirectToExitPolicy,
    FailPolicy, Layer1Claim, Layer2Engine, ManualPathSpec, ManualRouteConfig, OutboundTarget, ProbeSettings,
    RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::telemetry::AlertSeverity;
use chain_outbound::{AssetPool, build_exit_paths, compile_mode_2a, rebind_workspace, validate_exit_dag};
use serde_yaml_ng::Value;

const SUB_A_YAML: &str = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "SG-01", type: ss, server: sg1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "US-W2", type: ss, server: usw2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
proxy-groups:
  - { name: "AllRelays", type: select, proxies: ["HK-01", "SG-01", "US-W2"] }
"#;

const SUB_B_YAML: &str = r#"
proxies:
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
  - { name: "JP-Home", type: socks5, server: 45.10.20.30, port: 1080, username: u2, password: p2 }
"#;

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

#[test]
fn fingerprint_rebinds_renamed_node_seamlessly() {
    let pool1 = sample_pool();
    let mut exit = make_exit(&pool1);
    let renamed_sub_b = r#"
proxies:
  - { name: "US-Static-Renamed", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
  - { name: "JP-Home", type: socks5, server: 45.10.20.30, port: 1080, username: u2, password: p2 }
"#;
    let pool2 = AssetPool::from_raw_yaml([("s1", "SubA", SUB_A_YAML), ("s2", "SubB", renamed_sub_b)]).unwrap();
    let mut workspace = ChainWorkspaceConfig {
        chain_exits: vec![exit.clone()],
        ..ChainWorkspaceConfig::default()
    };

    let alerts = rebind_workspace(&mut workspace, &pool2);
    assert!(alerts.is_empty());
    exit = workspace.chain_exits.remove(0);
    assert_eq!(exit.exit_node.display_name, "US-Static-Renamed");
}

#[test]
fn compiler_seals_missing_exit_claims_fail_closed_and_isolates_global() {
    let pool = sample_pool();
    let exit = make_exit(&pool);
    let workspace = ChainWorkspaceConfig {
        version: 1,
        routing: ClientRoutingConfig {
            mode: RoutingMode::Global,
            layer1_claims: vec![
                Layer1Claim {
                    id: "c1".to_owned(),
                    name: "CorpBrowser".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Process("chrome.exe".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "missing_exit".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c2".to_owned(),
                    name: "ActiveClaim".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("corp.example.com".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "exit_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
            ],
            layer2_engine: Layer2Engine::default(),
            default_outbound: OutboundTarget::Direct,
            global_outbound: OutboundTarget::Direct,
        },
        chain_exits: vec![exit],
        probe: ProbeSettings::default(),
        ..ChainWorkspaceConfig::default()
    };

    let out = compile_mode_2a(&workspace, &pool, 17899).unwrap();
    assert!(
        out.alerts
            .iter()
            .any(|a| a.code == "LAYER1_CLAIM_FAIL_CLOSED" && a.severity == AlertSeverity::Error)
    );
    assert!(out.global_bypass_warning.is_some());

    let rules = out.config.get("rules").and_then(Value::as_sequence).unwrap();
    assert!(
        rules
            .iter()
            .any(|r| r.as_str() == Some("PROCESS-NAME,chrome.exe,REJECT"))
    );

    let groups = out.config.get("proxy-groups").and_then(Value::as_sequence).unwrap();
    let global = groups
        .iter()
        .find(|g| g.get("name").and_then(Value::as_str) == Some("GLOBAL"))
        .unwrap();
    let global_members = global.get("proxies").and_then(Value::as_sequence).unwrap();
    assert!(global_members.iter().any(|m| m.as_str() == Some("_co.exit_us.sel")));
    assert!(!global_members.iter().any(|m| {
        m.as_str()
            .is_some_and(|s| s.contains(".u.") || s.contains(".p1.") || s.contains(".p2.") || s.contains(".direct"))
    }));
}

#[test]
fn dag_allows_zero_hop_manual_direct_and_rejects_self_loop() {
    let pool = sample_pool();
    let mut exit = make_exit(&pool);
    exit.manual_route.primary = Some(ManualPathSpec {
        hops: Vec::new(),
        ..Default::default()
    });
    assert!(validate_exit_dag(&exit).is_ok());

    exit.manual_route.primary = Some(ManualPathSpec {
        hops: vec![exit.exit_node.clone()],
        ..Default::default()
    });
    assert!(validate_exit_dag(&exit).is_err());
}

#[test]
fn fp_exclusion_targets_exact_node_and_internal_groups_are_hidden() {
    assert_eq!(DirectToExitPolicy::default(), DirectToExitPolicy::Candidate);

    let sub_yaml = r#"
proxies:
  - { name: "HK-01", type: ss, server: hk1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "HK-01-Backup", type: ss, server: hk2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "US-Static", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;
    let pool = AssetPool::from_raw_yaml([("s1", "Sub", sub_yaml)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    let hk1 = &sub.nodes[0];
    let hk2 = &sub.nodes[1];
    let us_exit = sub.nodes[2].to_node_ref();

    let exit = ChainExitConfig {
        id: "exit_us".to_owned(),
        display_name: "US-Office".to_owned(),
        exit_node: us_exit,
        board_id: "default".to_owned(),
        direct_to_exit: DirectToExitPolicy::default(),
        paused: false,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![RelaySourceItem::Subscription {
                source_id: "s1".to_owned(),
                label: "Sub".to_owned(),
                exclude: vec![format!("fp:{}", hk1.fingerprint)],
                instance_id: None,
            }],
            tier2_sources: Vec::new(),
            exclude: Vec::new(),
            max_per_entry: 2,
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig::default(),
    };

    let paths = build_exit_paths(&exit, &pool);
    assert!(
        !paths
            .iter()
            .any(|p| p.hops.iter().any(|h| h.fingerprint == hk1.fingerprint))
    );
    assert!(
        paths
            .iter()
            .any(|p| p.hops.iter().any(|h| h.fingerprint == hk2.fingerprint))
    );
    assert!(paths.iter().any(|p| p.hops.is_empty()));

    let workspace = ChainWorkspaceConfig {
        chain_exits: vec![exit],
        ..ChainWorkspaceConfig::default()
    };
    let out = compile_mode_2a(&workspace, &pool, 17899).unwrap();
    let groups = out.config.get("proxy-groups").and_then(Value::as_sequence).unwrap();
    for g in groups {
        let name = g.get("name").and_then(Value::as_str).unwrap();
        let hidden = g.get("hidden").and_then(Value::as_bool) == Some(true);
        if name.starts_with("_co.") {
            assert!(hidden, "expected {name} to be hidden");
        } else if name == "GLOBAL" {
            assert!(!hidden, "GLOBAL must stay visible");
        }
    }
}
