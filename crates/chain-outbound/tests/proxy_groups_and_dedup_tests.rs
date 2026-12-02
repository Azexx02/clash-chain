#![allow(clippy::unwrap_used, clippy::expect_used)]

use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, CustomProxyGroup,
    CustomProxyGroupType, DirectToExitPolicy, FailPolicy, GraphEndpoint, Layer1Claim, ManualEdgePriority,
    ManualGraphEdge, ManualRouteConfig, OutboundTarget, RelayPoolConfig, RelaySourceItem, RelayTierMode, RoutingMode,
};
use chain_outbound::{AssetPool, compile_workspace, validate_exit_dag_with_pool};
use serde_yaml_ng::Value;

const DUP_PSEUDO_YAML: &str = r#"
proxies:
  - { name: "剩余流量：7.05 GB", type: ss, server: 127.0.0.1, port: 80, cipher: aes-128-gcm, password: "x" }
  - { name: "套餐到期：2026-12-31", type: ss, server: 127.0.0.1, port: 80, cipher: aes-128-gcm, password: "x" }
  - { name: "A", type: ss, server: a.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "B", type: ss, server: b.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
proxy-groups:
  - { name: "SG1", type: select, proxies: ["剩余流量：7.05 GB", "A", "B"] }
"#;

const MIRROR_SUB_YAML: &str = r#"
proxies:
  - { name: "A-Mirror", type: ss, server: a.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "C", type: ss, server: c.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
"#;

#[test]
fn duplicate_fingerprint_pseudo_nodes_are_all_preserved() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", DUP_PSEUDO_YAML)]).unwrap();
    let sub = pool.subscription("s1").unwrap();
    assert_eq!(sub.nodes.len(), 5);
    assert_eq!(sub.nodes[0].display_name, "剩余流量：7.05 GB");
    assert_eq!(sub.nodes[1].display_name, "套餐到期：2026-12-31");
    assert_ne!(sub.nodes[0].fingerprint, sub.nodes[1].fingerprint);
}

#[test]
fn prevents_node_a_to_node_a_across_packages_and_direct_node() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", DUP_PSEUDO_YAML), ("s2", "Sub2", MIRROR_SUB_YAML)]).unwrap();
    let s1 = pool.subscription("s1").unwrap();
    let a = s1.nodes[2].to_node_ref();
    let b = s1.nodes[3].to_node_ref();
    let exit_node = s1.nodes[4].to_node_ref();

    let exit_pkg_pair = ChainExitConfig {
        id: "exit_pkg".to_owned(),
        display_name: "ExitPkg".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Split2Tier,
            tier1_sources: vec![RelaySourceItem::Subscription {
                source_id: "s1".to_owned(),
                label: "Sub1".to_owned(),
                exclude: vec![],
                instance_id: None,
            }],
            tier2_sources: vec![RelaySourceItem::Subscription {
                source_id: "s2".to_owned(),
                label: "Sub2".to_owned(),
                exclude: vec![],
                instance_id: None,
            }],
            ..RelayPoolConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let workspace = ChainWorkspaceConfig {
        chain_exits: vec![exit_pkg_pair],
        ..ChainWorkspaceConfig::default()
    };
    let out = compile_workspace(&workspace, &pool, 18080).unwrap();
    let compiled = out.compiled_exits.get("exit_pkg").unwrap();
    for path in &compiled.paths {
        if path.hops.len() >= 2 {
            assert_ne!(
                path.hops[0].fingerprint, path.hops[1].fingerprint,
                "Node A -> Node A appeared in path {:?}",
                path.path_id
            );
        }
        assert!(path.hops.iter().all(|n| n.fingerprint != exit_node.fingerprint));
    }

    let invalid_direct = ChainExitConfig {
        id: "exit_bad".to_owned(),
        display_name: "Bad".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![
                RelaySourceItem::Node { node: a.clone() },
                RelaySourceItem::Node { node: b },
            ],
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges: vec![ManualGraphEdge {
                id: "dup_edge".to_owned(),
                from: GraphEndpoint::Node { node: a.clone() },
                to: GraphEndpoint::Subscription {
                    source_id: "s2".to_owned(),
                    instance_id: None,
                },
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Backup,
            }],
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let s2_mirror_a = pool.subscription("s2").unwrap().nodes[0].to_node_ref();
    assert_eq!(a.fingerprint, s2_mirror_a.fingerprint);
    let mut manual_self = invalid_direct.clone();
    manual_self.manual_route.edges[0].to = GraphEndpoint::Node { node: s2_mirror_a };
    let err = validate_exit_dag_with_pool(&manual_self, &pool).unwrap_err();
    assert!(!err.to_string().is_empty());

    let out_pkg = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![invalid_direct],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        18080,
    )
    .unwrap();
    for path in &out_pkg.compiled_exits["exit_bad"].paths {
        if path.hops.len() >= 2 {
            assert_ne!(path.hops[0].fingerprint, path.hops[1].fingerprint);
        }
    }
}

#[test]
fn compiles_custom_and_source_proxy_groups_in_claims_and_filters_excluded() {
    let pool = AssetPool::from_raw_yaml([("s1", "Sub1", DUP_PSEUDO_YAML)]).unwrap();
    let s1 = pool.subscription("s1").unwrap();
    let pseudo = s1.nodes[0].to_node_ref();
    let a = s1.nodes[2].to_node_ref();
    let b = s1.nodes[3].to_node_ref();
    let exit_node = s1.nodes[4].to_node_ref();

    let workspace = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "exit_1".to_owned(),
            display_name: "Exit1".to_owned(),
            exit_node,
            direct_to_exit: DirectToExitPolicy::Candidate,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::Subscription {
                    source_id: "s1".to_owned(),
                    label: "Sub1".to_owned(),
                    exclude: vec![],
                    instance_id: None,
                }],
                ..RelayPoolConfig::default()
            },
            ..ChainExitConfig::default()
        }],
        excluded_relay_nodes: vec![format!("{}:{}", b.source_id, b.fingerprint)],
        subscription_excluded_nodes: vec![format!("{}:{}", pseudo.source_id, pseudo.fingerprint)],
        custom_groups: vec![CustomProxyGroup {
            id: "cg_work".to_owned(),
            name: "Work".to_owned(),
            group_type: CustomProxyGroupType::UrlTest,
            members: vec![pseudo.clone(), a.clone(), b.clone()],
            exit_ids: vec!["exit_1".to_owned()],
            url: "https://cp.cloudflare.com/generate_204".to_owned(),
            interval: 300,
        }],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            layer1_claims: vec![
                Layer1Claim {
                    id: "c1".to_owned(),
                    name: "Custom claim".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("api.openai.com".to_owned()),
                    target: ClaimTarget::CustomGroup {
                        group_id: "cg_work".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c2".to_owned(),
                    name: "Sub group claim".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("github.com".to_owned()),
                    target: ClaimTarget::SourceGroup {
                        source_id: "s1".to_owned(),
                        group_name: "SG1".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
            ],
            default_outbound: OutboundTarget::Direct,
            global_outbound: OutboundTarget::Direct,
            ..ClientRoutingConfig::default()
        },
        ..ChainWorkspaceConfig::default()
    };

    let out = compile_workspace(&workspace, &pool, 18080).unwrap();
    assert!(out.active_exit_ids.contains("exit_1"));

    let groups = out
        .config
        .get(Value::String("proxy-groups".to_owned()))
        .unwrap()
        .as_sequence()
        .unwrap();
    let custom_group = groups
        .iter()
        .find(|g| g.get(Value::String("name".to_owned())) == Some(&Value::String("_co.cg.cg_work".to_owned())))
        .expect("compiled custom proxy group should exist");
    let custom_members = custom_group
        .get(Value::String("proxies".to_owned()))
        .unwrap()
        .as_sequence()
        .unwrap();
    assert!(custom_members.contains(&Value::String("_co.exit_1.sel".to_owned())));
    let a_proxy = pool.find_node(&a).unwrap().effective_proxy_name().to_owned();
    let b_proxy = pool.find_node(&b).unwrap().effective_proxy_name().to_owned();
    let pseudo_proxy = pool.find_node(&pseudo).unwrap().effective_proxy_name().to_owned();
    assert!(custom_members.contains(&Value::String(a_proxy)));
    assert!(custom_members.contains(&Value::String(b_proxy.clone())));
    // Already-created custom proxy group preserves its members even after subscription removal
    assert!(custom_members.contains(&Value::String(pseudo_proxy)));

    // Compiled SourceGroup respects subscription_excluded_nodes, NOT workbench excluded_relay_nodes
    let sub_group = groups
        .iter()
        .find(|g| {
            g.get(Value::String("name".to_owned()))
                .and_then(Value::as_str)
                .is_some_and(|n| n.starts_with("_co.sg."))
        })
        .expect("compiled source proxy group should exist");
    let sub_members = sub_group
        .get(Value::String("proxies".to_owned()))
        .unwrap()
        .as_sequence()
        .unwrap();
    assert!(sub_members.contains(&Value::String(b_proxy)));
    assert!(
        !sub_members
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.contains("7.05")))
    );
    // Already-placed subscription package on canvas is unaffected by excluded_relay_nodes / subscription_excluded_nodes
    let exit_paths = &out.compiled_exits["exit_1"].paths;
    assert!(exit_paths.iter().any(|p| p.hops.contains(&b)));
}
