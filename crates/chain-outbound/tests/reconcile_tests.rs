use chain_outbound::{
    AlertSeverity, AssetPool, ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig,
    CustomProxyGroup, CustomProxyGroupType, DirectToExitPolicy, FailPolicy, GraphEndpoint, Layer1Claim, Layer2Engine,
    ManualEdgePriority, ManualGraphEdge, ManualPathMode, ManualPathSpec, ManualRouteConfig, OutboundTarget,
    ProbeSettings, RelayPoolConfig, RelaySourceItem, SubscriptionAsset, WorkbenchBoard, compile_workspace,
    reconcile_workspace,
};
use serde_yaml_ng::{Mapping, Value};

fn node_map(name: &str, server: &str, port: u64) -> Mapping {
    let mut m = Mapping::new();
    m.insert(Value::from("name"), Value::from(name));
    m.insert(Value::from("type"), Value::from("socks5"));
    m.insert(Value::from("server"), Value::from(server));
    m.insert(Value::from("port"), Value::from(port));
    m
}

fn sub_with_nodes(id: &str, label: &str, proxies: Vec<Mapping>) -> SubscriptionAsset {
    let mut m = Mapping::new();
    m.insert(
        Value::from("proxies"),
        Value::Sequence(proxies.into_iter().map(Value::Mapping).collect()),
    );
    SubscriptionAsset::from_mapping(id.to_owned(), label.to_owned(), &m)
}

#[test]
fn reconcile_prunes_deleted_upstream_node_and_avoids_ghost_alerts() {
    let initial_pool = AssetPool::from_subscriptions(vec![sub_with_nodes(
        "sub_a",
        "机场 A",
        vec![
            node_map("HK-Keep", "hk.example.com", 443),
            node_map("JP-Gone", "jp.example.com", 443),
            node_map("US-Exit", "us.example.com", 443),
        ],
    )]);
    let hk = initial_pool.all_nodes()[0].to_node_ref();
    let jp_gone = initial_pool.all_nodes()[1].to_node_ref();
    let us_exit = initial_pool.all_nodes()[2].to_node_ref();

    let relay_pool = RelayPoolConfig {
        tier1_sources: vec![
            RelaySourceItem::Node { node: hk.clone() },
            RelaySourceItem::Node { node: jp_gone.clone() },
            RelaySourceItem::CustomPackage {
                package_id: "pkg_jp".to_owned(),
                label: "JP Only".to_owned(),
                nodes: vec![jp_gone.clone()],
                exclude: Vec::new(),
                instance_id: None,
            },
        ],
        ..RelayPoolConfig::default()
    };
    let shared_edge = ManualGraphEdge {
        id: "e_gone".to_owned(),
        from: GraphEndpoint::Node { node: hk.clone() },
        to: GraphEndpoint::Node { node: jp_gone.clone() },
        source_handle: None,
        target_handle: None,
        priority: ManualEdgePriority::Backup,
    };

    let mut ws = ChainWorkspaceConfig {
        version: 1,
        routing: ClientRoutingConfig {
            default_outbound: OutboundTarget::RegularNode { node: jp_gone.clone() },
            ..ClientRoutingConfig::default()
        },
        boards: vec![WorkbenchBoard {
            id: "b1".to_owned(),
            name: "主力组".to_owned(),
            relay_pool: relay_pool.clone(),
            shared_edges: vec![shared_edge.clone()],
        }],
        chain_exits: vec![ChainExitConfig {
            id: "ex1".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_exit,
            board_id: "b1".to_owned(),
            direct_to_exit: DirectToExitPolicy::Candidate,
            paused: false,
            relay_pool,
            manual_route: ManualRouteConfig {
                primary: Some(ManualPathSpec {
                    hops: vec![jp_gone.clone()],
                    mode: ManualPathMode::Exact,
                }),
                backups: vec![ManualPathSpec {
                    hops: vec![hk.clone()],
                    mode: ManualPathMode::Exact,
                }],
                edges: vec![shared_edge],
                strict_manual_only: false,
            },
        }],
        custom_groups: vec![CustomProxyGroup {
            id: "cg1".to_owned(),
            name: "测试组".to_owned(),
            group_type: CustomProxyGroupType::UrlTest,
            members: vec![hk, jp_gone.clone()],
            exit_ids: vec!["deleted_exit".to_owned()],
            url: "https://cp.cloudflare.com/generate_204".to_owned(),
            interval: 300,
        }],
        subscription_excluded_nodes: vec![format!("{}:{}", jp_gone.source_id, jp_gone.fingerprint)],
        excluded_relay_nodes: vec![format!("{}:{}", jp_gone.source_id, jp_gone.fingerprint)],
        probe: ProbeSettings::default(),
    };

    let shrunk_pool = AssetPool::from_subscriptions(vec![sub_with_nodes(
        "sub_a",
        "机场 A",
        vec![
            node_map("HK-Keep", "hk.example.com", 443),
            node_map("US-Exit", "us.example.com", 443),
        ],
    )]);
    let res = reconcile_workspace(&mut ws, &shrunk_pool);
    assert!(res.changed);
    assert!(ws.subscription_excluded_nodes.is_empty());
    assert!(ws.excluded_relay_nodes.is_empty());
    assert_eq!(ws.custom_groups[0].members.len(), 1);
    assert!(ws.custom_groups[0].exit_ids.is_empty());
    assert_eq!(ws.routing.default_outbound, OutboundTarget::Direct);
    assert!(ws.boards[0].shared_edges.is_empty());
    assert!(ws.chain_exits[0].manual_route.edges.is_empty());
    assert!(ws.chain_exits[0].manual_route.primary.is_none());
    assert_eq!(ws.chain_exits[0].manual_route.backups.len(), 1);

    let pkg_alerts: Vec<_> = res.alerts.iter().filter(|a| a.code == "CUSTOM_PACKAGE_EMPTY").collect();
    assert_eq!(pkg_alerts.len(), 1);
    assert_eq!(pkg_alerts[0].nav_section.as_deref(), Some("workbench"));
    assert_eq!(pkg_alerts[0].board_id.as_deref(), Some("b1"));
    assert!(!res.alerts.iter().any(|a| a.code == "NODE_MISSING"));
}

#[test]
fn reconcile_does_not_prune_when_subscription_parse_failed() {
    let initial = AssetPool::from_subscriptions(vec![sub_with_nodes(
        "sub_a",
        "机场 A",
        vec![node_map("HK-1", "hk.example.com", 443)],
    )]);
    let hk = initial.all_nodes()[0].to_node_ref();
    let mut ws = ChainWorkspaceConfig {
        custom_groups: vec![CustomProxyGroup {
            id: "cg1".to_owned(),
            name: "G".to_owned(),
            group_type: CustomProxyGroupType::Select,
            members: vec![hk],
            exit_ids: Vec::new(),
            url: String::new(),
            interval: 300,
        }],
        ..ChainWorkspaceConfig::default()
    };

    let failed_pool = AssetPool::from_subscriptions(vec![SubscriptionAsset::failed(
        "sub_a".to_owned(),
        "机场 A".to_owned(),
        "boom".to_owned(),
    )]);
    let res = reconcile_workspace(&mut ws, &failed_pool);
    assert!(!res.changed);
    assert_eq!(ws.custom_groups[0].members.len(), 1);
}

#[test]
fn missing_exit_and_claim_nodes_fail_closed_with_single_located_alert() {
    let initial = AssetPool::from_subscriptions(vec![sub_with_nodes(
        "sub_a",
        "机场 A",
        vec![
            node_map("US-Exit", "us.example.com", 443),
            node_map("HK-Claim", "hk.example.com", 443),
        ],
    )]);
    let us = initial.all_nodes()[0].to_node_ref();
    let hk = initial.all_nodes()[1].to_node_ref();
    let mut ws = ChainWorkspaceConfig {
        version: 1,
        routing: ClientRoutingConfig {
            layer1_claims: vec![Layer1Claim {
                id: "cl1".to_owned(),
                name: "Locked".to_owned(),
                enabled: true,
                match_rule: ClaimMatch::Domain("example.com".to_owned()),
                target: ClaimTarget::RegularNode { node: hk },
                fail_policy: FailPolicy::FailClosed,
            }],
            layer2_engine: Layer2Engine::default(),
            ..ClientRoutingConfig::default()
        },
        boards: vec![WorkbenchBoard {
            id: "b_main".to_owned(),
            name: "主力组".to_owned(),
            relay_pool: RelayPoolConfig::default(),
            shared_edges: Vec::new(),
        }],
        chain_exits: vec![ChainExitConfig {
            id: "ex_us".to_owned(),
            display_name: "US Home".to_owned(),
            exit_node: us,
            board_id: "b_main".to_owned(),
            ..ChainExitConfig::default()
        }],
        ..ChainWorkspaceConfig::default()
    };

    let empty_pool = AssetPool::from_subscriptions(vec![sub_with_nodes("sub_a", "机场 A", Vec::new())]);
    let rebind = reconcile_workspace(&mut ws, &empty_pool);
    assert!(rebind.alerts.is_empty());
    assert_eq!(ws.chain_exits.len(), 1);

    let compiled = compile_workspace(&ws, &empty_pool, 17899).unwrap();
    let exit_alert = compiled.alerts.iter().find(|a| a.code == "EXIT_NODE_MISSING").unwrap();
    assert_eq!(exit_alert.severity, AlertSeverity::Error);
    assert_eq!(exit_alert.nav_section.as_deref(), Some("workbench"));
    assert_eq!(exit_alert.board_id.as_deref(), Some("b_main"));
    assert!(exit_alert.message.contains("机场 A"));

    let claim_alert = compiled
        .alerts
        .iter()
        .find(|a| a.code == "LAYER1_CLAIM_FAIL_CLOSED")
        .unwrap();
    assert_eq!(claim_alert.nav_section.as_deref(), Some("routing"));
    assert!(!compiled.alerts.iter().any(|a| a.code == "NODE_MISSING"));
}
