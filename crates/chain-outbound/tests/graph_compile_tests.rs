#![allow(clippy::unwrap_used, clippy::expect_used)]

use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, DirectToExitPolicy, GraphEndpoint, ManualEdgePriority, ManualGraphEdge,
    ManualPathMode, ManualPathSpec, ManualRouteConfig, RelayPoolConfig, RelaySourceItem, RelayTierMode,
};
use chain_outbound::{AssetPool, PathOrigin, compile_workspace, validate_exit_dag_with_pool};

const GRAPH_YAML: &str = r#"
proxies:
  - { name: "A", type: ss, server: a.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "B", type: ss, server: b.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "C", type: ss, server: c.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
  - { name: "Exit", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
proxy-groups:
  - { name: "G1", type: select, proxies: ["B", "C"] }
"#;

fn pool() -> AssetPool {
    AssetPool::from_raw_yaml([("s1", "Sub1", GRAPH_YAML)]).unwrap()
}

#[test]
fn graph_coupled_segment_only_orders_unconstrained_auto1_first_and_competes_fairly() {
    let pool = pool();
    let sub = pool.subscription("s1").unwrap();
    let a = sub.nodes[0].to_node_ref();
    let b = sub.nodes[1].to_node_ref();
    let c = sub.nodes[2].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();

    let exit = ChainExitConfig {
        id: "exit_us".to_owned(),
        display_name: "US".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        paused: false,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![
                RelaySourceItem::Node { node: a.clone() },
                RelaySourceItem::Node { node: b.clone() },
                RelaySourceItem::Node { node: c.clone() },
            ],
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges: vec![ManualGraphEdge {
                id: "e1".to_owned(),
                from: GraphEndpoint::Node { node: a.clone() },
                to: GraphEndpoint::Node { node: b.clone() },
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Backup,
            }],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    assert!(validate_exit_dag_with_pool(&exit, &pool).is_ok());

    let ws = ChainWorkspaceConfig {
        chain_exits: vec![exit],
        ..ChainWorkspaceConfig::default()
    };
    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = compiled.compiled_exits.get("exit_us").unwrap();

    // Unconstrained 1-hop paths [B], [C] come BEFORE coupled [A, B], and [A, B] is Auto2Hop (not ManualPrimary).
    assert_eq!(info.paths[0].origin, PathOrigin::Auto1Hop);
    assert!(info.paths[0].hops == vec![b.clone()] || info.paths[0].hops == vec![c.clone()]);
    let ab = info
        .paths
        .iter()
        .find(|p| p.hops == vec![a.clone(), b.clone()])
        .unwrap();
    assert_eq!(ab.origin, PathOrigin::Auto2Hop);
    assert!(!info.paths.iter().any(|p| p.hops == vec![a.clone()]));
    assert!(!info.paths.iter().any(|p| p.hops == vec![a.clone(), c.clone()]));
}

#[test]
fn graph_local_to_a_plus_a_to_b_compiles_exact_chain_and_capsule_edges_expand() {
    let pool = pool();
    let sub = pool.subscription("s1").unwrap();
    let a = sub.nodes[0].to_node_ref();
    let b = sub.nodes[1].to_node_ref();
    let c = sub.nodes[2].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();

    let exit_chain = ChainExitConfig {
        id: "exit_us".to_owned(),
        display_name: "US".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![
                RelaySourceItem::Node { node: a.clone() },
                RelaySourceItem::Node { node: b.clone() },
                RelaySourceItem::Node { node: c.clone() },
            ],
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges: vec![
                ManualGraphEdge {
                    id: "e1".to_owned(),
                    from: GraphEndpoint::Node { node: a.clone() },
                    to: GraphEndpoint::Node { node: b.clone() },
                    source_handle: None,
                    target_handle: None,
                    priority: ManualEdgePriority::Priority,
                },
                ManualGraphEdge {
                    id: "e2".to_owned(),
                    from: GraphEndpoint::Local,
                    to: GraphEndpoint::Node { node: a.clone() },
                    source_handle: None,
                    target_handle: None,
                    priority: ManualEdgePriority::Priority,
                },
            ],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let ws1 = ChainWorkspaceConfig {
        chain_exits: vec![exit_chain],
        ..ChainWorkspaceConfig::default()
    };
    let out1 = compile_workspace(&ws1, &pool, 17899).unwrap();
    let info1 = &out1.compiled_exits["exit_us"];
    assert_eq!(info1.paths.len(), 1);
    assert_eq!(info1.paths[0].hops, vec![a.clone(), b.clone()]);
    assert_eq!(info1.paths[0].origin, PathOrigin::ManualPrimary);

    // Capsule edge: Local -> Group(G1) -> Exit compiles G1 members (B, C) as 1-hop ManualBackup (default Backup).
    let exit_capsule = ChainExitConfig {
        id: "exit_cap".to_owned(),
        display_name: "US-Cap".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![RelaySourceItem::Group {
                source_id: "s1".to_owned(),
                group_name: "G1".to_owned(),
                exclude: Vec::new(),
                instance_id: None,
            }],
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges: vec![ManualGraphEdge {
                id: "cap1".to_owned(),
                from: GraphEndpoint::Local,
                to: GraphEndpoint::Group {
                    source_id: "s1".to_owned(),
                    group_name: "G1".to_owned(),
                    instance_id: None,
                },
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Backup,
            }],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let ws2 = ChainWorkspaceConfig {
        chain_exits: vec![exit_capsule],
        ..ChainWorkspaceConfig::default()
    };
    let out2 = compile_workspace(&ws2, &pool, 17899).unwrap();
    let info2 = &out2.compiled_exits["exit_cap"];
    assert!(
        info2
            .paths
            .iter()
            .any(|p| p.hops == std::slice::from_ref(&b) && p.origin == PathOrigin::ManualBackup)
    );
    assert!(
        info2
            .paths
            .iter()
            .any(|p| p.hops == std::slice::from_ref(&c) && p.origin == PathOrigin::ManualBackup)
    );

    // Same-package multi-hop suppression: nodes from the same Subscription capsule cannot form 2-hop chains.
    let exit_pkg = ChainExitConfig {
        id: "exit_pkg".to_owned(),
        display_name: "US-Pkg".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: vec![RelaySourceItem::Subscription {
                source_id: "s1".to_owned(),
                label: "Sub1".to_owned(),
                exclude: Vec::new(),
                instance_id: None,
            }],
            max_hops: 2,
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges: vec![ManualGraphEdge {
                id: "pkg1".to_owned(),
                from: GraphEndpoint::Local,
                to: GraphEndpoint::Node { node: a },
                source_handle: None,
                target_handle: None,
                priority: ManualEdgePriority::Priority,
            }],
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let ws3 = ChainWorkspaceConfig {
        chain_exits: vec![exit_pkg],
        ..ChainWorkspaceConfig::default()
    };
    let out3 = compile_workspace(&ws3, &pool, 17899).unwrap();
    let info3 = &out3.compiled_exits["exit_pkg"];
    assert!(info3.paths.iter().all(|p| p.hops.len() <= 1));
}

#[test]
fn priority_manual_edges_precede_backup_manual_edges() {
    let pool = pool();
    let sub = pool.subscription("s1").unwrap();
    let a = sub.nodes[0].to_node_ref();
    let b = sub.nodes[1].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();
    let exit = ChainExitConfig {
        id: "exit_prio".to_owned(),
        display_name: "US".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier1_sources: vec![
                RelaySourceItem::Node { node: a.clone() },
                RelaySourceItem::Node { node: b.clone() },
            ],
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges: vec![
                ManualGraphEdge {
                    id: "bk".to_owned(),
                    from: GraphEndpoint::Local,
                    to: GraphEndpoint::Node { node: a.clone() },
                    source_handle: None,
                    target_handle: None,
                    priority: ManualEdgePriority::Backup,
                },
                ManualGraphEdge {
                    id: "pr".to_owned(),
                    from: GraphEndpoint::Local,
                    to: GraphEndpoint::Node { node: b.clone() },
                    source_handle: None,
                    target_handle: None,
                    priority: ManualEdgePriority::Priority,
                },
            ],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let ws = ChainWorkspaceConfig {
        chain_exits: vec![exit],
        ..ChainWorkspaceConfig::default()
    };
    let out = compile_workspace(&ws, &pool, 17899).unwrap();
    let info = &out.compiled_exits["exit_prio"];
    assert_eq!(info.paths[0].hops, vec![b]);
    assert_eq!(info.paths[0].origin, PathOrigin::ManualPrimary);
    assert!(
        info.paths
            .iter()
            .any(|p| p.hops == vec![a.clone()] && p.origin == PathOrigin::ManualBackup)
    );
}

fn edge(id: &str, from: GraphEndpoint, to: GraphEndpoint, priority: ManualEdgePriority) -> ManualGraphEdge {
    ManualGraphEdge {
        id: id.to_owned(),
        from,
        to,
        source_handle: None,
        target_handle: None,
        priority,
    }
}

#[test]
fn max_hops_3_compiles_and_emits_chained_dialer_proxies() {
    let pool = pool();
    let sub = pool.subscription("s1").unwrap();
    let a = sub.nodes[0].to_node_ref();
    let b = sub.nodes[1].to_node_ref();
    let c = sub.nodes[2].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();

    let relay_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Unified,
        tier1_sources: vec![
            RelaySourceItem::Node { node: a.clone() },
            RelaySourceItem::Node { node: b.clone() },
            RelaySourceItem::Node { node: c.clone() },
        ],
        max_hops: 3,
        ..RelayPoolConfig::default()
    };

    let exit_anchored = ChainExitConfig {
        id: "exit_3hop".to_owned(),
        display_name: "US-3Hop".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: relay_pool.clone(),
        manual_route: ManualRouteConfig {
            edges: vec![
                edge(
                    "e1",
                    GraphEndpoint::Local,
                    GraphEndpoint::Node { node: a.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "e2",
                    GraphEndpoint::Node { node: a.clone() },
                    GraphEndpoint::Node { node: b.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "e3",
                    GraphEndpoint::Node { node: b.clone() },
                    GraphEndpoint::Node { node: c.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "e4",
                    GraphEndpoint::Node { node: c.clone() },
                    GraphEndpoint::Exit,
                    ManualEdgePriority::Priority,
                ),
            ],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    assert!(validate_exit_dag_with_pool(&exit_anchored, &pool).is_ok());

    let out = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_anchored],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    let info = &out.compiled_exits["exit_3hop"];
    assert_eq!(info.paths.len(), 1);
    let path = &info.paths[0];
    assert_eq!(path.hops, vec![a.clone(), b.clone(), c.clone()]);
    assert_eq!(path.helper_obj_names.len(), 2);

    let proxies = out.config["proxies"].as_sequence().unwrap();
    let dialer_of = |name: &str| -> String {
        proxies
            .iter()
            .find(|p| p["name"].as_str() == Some(name))
            .and_then(|p| p["dialer-proxy"].as_str())
            .unwrap()
            .to_owned()
    };
    assert_eq!(dialer_of(&path.obj_name), path.helper_obj_names[1]);
    assert_eq!(dialer_of(&path.helper_obj_names[1]), path.helper_obj_names[0]);
    assert_eq!(
        dialer_of(&path.helper_obj_names[0]),
        info.relay_proxy_map[&(a.source_id.clone(), a.fingerprint.clone())]
    );

    let exit_coupled = ChainExitConfig {
        id: "exit_3hop_coupled".to_owned(),
        display_name: "US-3Hop-Coupled".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool,
        manual_route: ManualRouteConfig {
            edges: vec![
                edge(
                    "c1",
                    GraphEndpoint::Node { node: a.clone() },
                    GraphEndpoint::Node { node: b.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "c2",
                    GraphEndpoint::Node { node: b.clone() },
                    GraphEndpoint::Node { node: c.clone() },
                    ManualEdgePriority::Priority,
                ),
            ],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let out_coupled = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_coupled],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    let expected = vec![a, b, c];
    assert!(
        out_coupled.compiled_exits["exit_3hop_coupled"]
            .paths
            .iter()
            .any(|p| p.hops == expected)
    );
}

#[test]
fn max_hops_1_suppresses_2hop_auto_and_paired_manual() {
    let pool = pool();
    let sub = pool.subscription("s1").unwrap();
    let a = sub.nodes[0].to_node_ref();
    let b = sub.nodes[1].to_node_ref();
    let exit_node = sub.nodes[3].to_node_ref();
    let relay_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Unified,
        tier1_sources: vec![
            RelaySourceItem::Node { node: a.clone() },
            RelaySourceItem::Node { node: b.clone() },
        ],
        max_hops: 1,
        ..RelayPoolConfig::default()
    };

    // Anchored entry without exit edge + auto pool enabled -> 1-hop only.
    let exit_entry = ChainExitConfig {
        id: "exit_1hop".to_owned(),
        display_name: "US-1Hop".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: relay_pool.clone(),
        manual_route: ManualRouteConfig {
            edges: vec![edge(
                "e1",
                GraphEndpoint::Local,
                GraphEndpoint::Node { node: a.clone() },
                ManualEdgePriority::Priority,
            )],
            strict_manual_only: false,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let out1 = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_entry],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    let paths1 = &out1.compiled_exits["exit_1hop"].paths;
    assert!(paths1.iter().all(|p| p.hops.len() <= 1));
    assert!(
        paths1
            .iter()
            .any(|p| p.hops == vec![a.clone()] && p.origin == PathOrigin::ManualPrimary)
    );

    // Separate entry + exit anchor with max_hops = 1 must not pair into 2-hop [A, B].
    let exit_split_anchors = ChainExitConfig {
        id: "exit_1hop_split".to_owned(),
        display_name: "US-1Hop-Split".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: relay_pool.clone(),
        manual_route: ManualRouteConfig {
            edges: vec![
                edge(
                    "e1",
                    GraphEndpoint::Local,
                    GraphEndpoint::Node { node: a.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "e2",
                    GraphEndpoint::Node { node: b.clone() },
                    GraphEndpoint::Exit,
                    ManualEdgePriority::Priority,
                ),
            ],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let out2 = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_split_anchors],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    assert!(out2.compiled_exits["exit_1hop_split"].paths.is_empty());

    // Legacy ManualPathMode::Exact with 2 hops is rejected when max_hops = 1.
    let legacy_2hop = ChainExitConfig {
        id: "exit_legacy_1hop".to_owned(),
        display_name: "US-Legacy".to_owned(),
        exit_node,
        relay_pool,
        manual_route: ManualRouteConfig {
            primary: Some(ManualPathSpec {
                hops: vec![a, b],
                mode: ManualPathMode::Exact,
            }),
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    assert!(validate_exit_dag_with_pool(&legacy_2hop, &pool).is_err());
}
