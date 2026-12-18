#![allow(clippy::unwrap_used, clippy::expect_used)]

use chain_outbound::model::{
    ChainExitConfig, ChainWorkspaceConfig, DirectToExitPolicy, GraphEndpoint, ManualEdgePriority, ManualGraphEdge,
    ManualRouteConfig, RelayPoolConfig, RelaySourceItem, RelayTierMode,
};
use chain_outbound::{AssetPool, PathOrigin, compile_workspace};

const MULTI_AUTO_YAML: &str = r#"
proxies:
  - { name: "R1-HK", type: ss, server: r1.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p1" }
  - { name: "R2-TW", type: ss, server: r2.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p2" }
  - { name: "R3-JP", type: ss, server: r3.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p3" }
  - { name: "R4-SG", type: ss, server: r4.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p4" }
  - { name: "R5-KR", type: ss, server: r5.relay.example.com, port: 8388, cipher: aes-128-gcm, password: "p5" }
  - { name: "Exit-US", type: socks5, server: 80.174.176.197, port: 1080, username: u1, password: p1 }
"#;

fn multi_pool() -> AssetPool {
    AssetPool::from_raw_yaml([("s1", "Sub1", MULTI_AUTO_YAML)]).unwrap()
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
fn auto_max_hops_1_disables_auto_2hop_while_allowing_manual_2hop() {
    let pool = multi_pool();
    let sub = pool.subscription("s1").unwrap();
    let r1 = sub.nodes[0].to_node_ref();
    let r2 = sub.nodes[1].to_node_ref();
    let exit_node = sub.nodes[5].to_node_ref();

    let base_pool = RelayPoolConfig {
        tier_mode: RelayTierMode::Unified,
        tier1_sources: vec![
            RelaySourceItem::Node { node: r1.clone() },
            RelaySourceItem::Node { node: r2.clone() },
        ],
        max_hops: 2,
        auto_max_hops: 1,
        ..RelayPoolConfig::default()
    };

    // Full auto pool with auto_max_hops = 1 emits 1-hop paths only.
    let exit_auto = ChainExitConfig {
        id: "ex_auto1".to_owned(),
        display_name: "US-Auto1".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: base_pool.clone(),
        manual_route: ManualRouteConfig::default(),
        ..ChainExitConfig::default()
    };
    let out_auto = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_auto],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    let auto_paths = &out_auto.compiled_exits["ex_auto1"].paths;
    assert_eq!(auto_paths.len(), 2);
    assert!(auto_paths.iter().all(|p| p.hops.len() == 1));

    // Single-side Local -> R1 with auto_max_hops = 1 does NOT auto-append 2nd hop.
    let exit_entry_only = ChainExitConfig {
        id: "ex_entry1".to_owned(),
        display_name: "US-Entry1".to_owned(),
        exit_node: exit_node.clone(),
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: base_pool.clone(),
        manual_route: ManualRouteConfig {
            edges: vec![edge(
                "e1",
                GraphEndpoint::Local,
                GraphEndpoint::Node { node: r1.clone() },
                ManualEdgePriority::Priority,
            )],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let out_entry = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_entry_only],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    let entry_paths = &out_entry.compiled_exits["ex_entry1"].paths;
    assert_eq!(entry_paths.len(), 1);
    assert_eq!(entry_paths[0].hops, vec![r1.clone()]);

    // Manual 2-hop Local -> R1 -> R2 -> Exit still compiles because max_hops = 2.
    let exit_manual2 = ChainExitConfig {
        id: "ex_manual2".to_owned(),
        display_name: "US-Manual2".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: base_pool,
        manual_route: ManualRouteConfig {
            edges: vec![
                edge(
                    "m1",
                    GraphEndpoint::Local,
                    GraphEndpoint::Node { node: r1.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "m2",
                    GraphEndpoint::Node { node: r1.clone() },
                    GraphEndpoint::Node { node: r2.clone() },
                    ManualEdgePriority::Priority,
                ),
                edge(
                    "m3",
                    GraphEndpoint::Node { node: r2.clone() },
                    GraphEndpoint::Exit,
                    ManualEdgePriority::Priority,
                ),
            ],
            strict_manual_only: true,
            ..ManualRouteConfig::default()
        },
        ..ChainExitConfig::default()
    };
    let out_manual = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit_manual2],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    assert_eq!(out_manual.compiled_exits["ex_manual2"].paths.len(), 1);
    assert_eq!(out_manual.compiled_exits["ex_manual2"].paths[0].hops, vec![r1, r2]);
}

#[test]
fn auto_max_hops_3_and_4_emit_pruned_multi_hop_auto_paths_and_dialer_chains() {
    let pool = multi_pool();
    let sub = pool.subscription("s1").unwrap();
    let exit_node = sub.nodes[5].to_node_ref();

    let exit = ChainExitConfig {
        id: "ex_auto4".to_owned(),
        display_name: "US-Auto4".to_owned(),
        exit_node,
        direct_to_exit: DirectToExitPolicy::Off,
        relay_pool: RelayPoolConfig {
            tier_mode: RelayTierMode::Unified,
            tier1_sources: (0..5)
                .map(|i| RelaySourceItem::Node {
                    node: sub.nodes[i].to_node_ref(),
                })
                .collect(),
            max_hops: 4,
            auto_max_hops: 4,
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig::default(),
        ..ChainExitConfig::default()
    };

    let out = compile_workspace(
        &ChainWorkspaceConfig {
            chain_exits: vec![exit],
            ..ChainWorkspaceConfig::default()
        },
        &pool,
        17899,
    )
    .unwrap();
    let info = &out.compiled_exits["ex_auto4"];

    let paths_3: Vec<_> = info.paths.iter().filter(|p| p.hops.len() == 3).collect();
    let paths_4: Vec<_> = info.paths.iter().filter(|p| p.hops.len() == 4).collect();
    assert!((1..=6).contains(&paths_3.len()));
    assert!((1..=4).contains(&paths_4.len()));
    assert!(
        paths_3
            .iter()
            .all(|p| p.origin == PathOrigin::Auto2Hop && p.helper_obj_names.len() == 2)
    );
    assert!(
        paths_4
            .iter()
            .all(|p| p.origin == PathOrigin::Auto2Hop && p.helper_obj_names.len() == 3)
    );

    let p4 = paths_4[0];
    let proxies = out.config["proxies"].as_sequence().unwrap();
    let dialer_of = |name: &str| -> String {
        proxies
            .iter()
            .find(|p| p["name"].as_str() == Some(name))
            .and_then(|p| p["dialer-proxy"].as_str())
            .unwrap()
            .to_owned()
    };
    assert_eq!(dialer_of(&p4.obj_name), p4.helper_obj_names[2]);
    assert_eq!(dialer_of(&p4.helper_obj_names[2]), p4.helper_obj_names[1]);
    assert_eq!(dialer_of(&p4.helper_obj_names[1]), p4.helper_obj_names[0]);
    let first_key = (p4.hops[0].source_id.clone(), p4.hops[0].fingerprint.clone());
    assert_eq!(dialer_of(&p4.helper_obj_names[0]), info.relay_proxy_map[&first_key]);
}
