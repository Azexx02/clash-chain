#![allow(clippy::unwrap_used, clippy::expect_used)]

use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, CustomProxyGroup, CustomProxyGroupType, DirectToExitPolicy, GraphEndpoint,
    ManualEdgePriority, ManualGraphEdge, ManualRouteConfig, RelayPoolConfig, RelaySourceItem, RelayTierMode,
    WorkbenchBoard,
};
use chain_outbound::{AssetPool, compile_workspace, rebind_workspace};

fn build_two_sub_pool() -> AssetPool {
    let sub_a = r#"
proxies:
  - { name: "HK-Relay", type: ss, server: hk.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
"#;
    let sub_b = r#"
proxies:
  - { name: "JP-Relay", type: ss, server: jp.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "US-Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;
    AssetPool::from_raw_yaml([("subA", "A", sub_a), ("subB", "B", sub_b)]).unwrap()
}

#[test]
fn custom_group_and_custom_package_expand_and_forbid_self_hop() {
    let pool = build_two_sub_pool();
    let hk = pool.subscription("subA").unwrap().nodes[0].to_node_ref();
    let jp = pool.subscription("subB").unwrap().nodes[0].to_node_ref();
    let us_exit = pool.subscription("subB").unwrap().nodes[1].to_node_ref();

    let cg = CustomProxyGroup {
        id: "cg_mix".to_owned(),
        name: "MixGroup".to_owned(),
        group_type: CustomProxyGroupType::UrlTest,
        members: vec![hk.clone(), us_exit.clone()],
        exit_ids: vec!["ex_us".to_owned()],
        url: "https://cp.cloudflare.com/generate_204".to_owned(),
        interval: 300,
    };

    let relay_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Split2Tier,
        tier1_sources: vec![RelaySourceItem::CustomGroup {
            group_id: "cg_mix".to_owned(),
            label: "OldName".to_owned(),
            exclude: Vec::new(),
            instance_id: None,
        }],
        tier2_sources: vec![RelaySourceItem::CustomPackage {
            package_id: "pkg_1".to_owned(),
            label: "BoardPkg".to_owned(),
            nodes: vec![jp.clone()],
            exclude: Vec::new(),
            instance_id: None,
        }],
        exclude: Vec::new(),
        max_per_entry: 2,
        max_hops: 2,
        auto_max_hops: 2,
    };

    let mut ws = ChainWorkspaceConfig {
        custom_groups: vec![cg],
        boards: vec![WorkbenchBoard {
            id: "default".to_owned(),
            name: "Default".to_owned(),
            relay_pool: relay_pool.clone(),
            shared_edges: Vec::new(),
        }],
        chain_exits: vec![ChainExitConfig {
            id: "ex_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool,
            manual_route: ManualRouteConfig {
                primary: None,
                backups: Vec::new(),
                edges: vec![
                    ManualGraphEdge {
                        id: "e1".to_owned(),
                        from: GraphEndpoint::Local,
                        to: GraphEndpoint::CustomGroup {
                            group_id: "cg_mix".to_owned(),
                            instance_id: None,
                        },
                        source_handle: None,
                        target_handle: None,
                        priority: ManualEdgePriority::Priority,
                    },
                    ManualGraphEdge {
                        id: "e2".to_owned(),
                        from: GraphEndpoint::CustomGroup {
                            group_id: "cg_mix".to_owned(),
                            instance_id: None,
                        },
                        to: GraphEndpoint::CustomPackage {
                            package_id: "pkg_1".to_owned(),
                            instance_id: None,
                        },
                        source_handle: None,
                        target_handle: None,
                        priority: ManualEdgePriority::Priority,
                    },
                ],
                strict_manual_only: true,
            },
        }],
        ..ChainWorkspaceConfig::default()
    };

    let alerts = rebind_workspace(&mut ws, &pool);
    assert!(alerts.is_empty());
    // Board relay pool label refreshed from custom group name.
    assert!(matches!(
        &ws.boards[0].relay_pool.tier1_sources[0],
        RelaySourceItem::CustomGroup { label, .. } if label == "MixGroup"
    ));

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("ex_us").unwrap();
    // Should compile HK -> JP -> US (excluding us_exit from cg_mix members).
    assert_eq!(info.paths.len(), 1);
    assert_eq!(info.paths[0].hops, vec![hk, jp]);
}

#[test]
fn single_custom_package_cross_sub_nodes_do_not_pair_with_each_other() {
    let pool = build_two_sub_pool();
    let hk = pool.subscription("subA").unwrap().nodes[0].to_node_ref();
    let jp = pool.subscription("subB").unwrap().nodes[0].to_node_ref();
    let us_exit = pool.subscription("subB").unwrap().nodes[1].to_node_ref();

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "ex_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Off,
            paused: false,
            relay_pool: RelayPoolConfig {
                tier_mode: RelayTierMode::Unified,
                tier1_sources: vec![RelaySourceItem::CustomPackage {
                    package_id: "pkg_mix".to_owned(),
                    label: "CrossSubPkg".to_owned(),
                    nodes: vec![hk, jp],
                    exclude: Vec::new(),
                    instance_id: None,
                }],
                tier2_sources: Vec::new(),
                exclude: Vec::new(),
                max_per_entry: 2,
                max_hops: 2,
                auto_max_hops: 2,
            },
            manual_route: ManualRouteConfig::default(),
        }],
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("ex_us").unwrap();
    // Single package only -> 1-hop paths only, no 2-hop self-pairing inside the same package.
    assert!(info.paths.iter().all(|p| p.hops.len() == 1));
    assert_eq!(info.paths.len(), 2);
}
