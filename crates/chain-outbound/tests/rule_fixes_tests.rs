use chain_outbound::{
    AssetPool, ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, DirectToExitPolicy,
    FailPolicy, GraphEndpoint, Layer1Claim, Layer2Engine, ManualEdgePriority, ManualGraphEdge, ManualRouteConfig,
    OutboundTarget, RelayPoolConfig, RelaySourceItem, RoutingMode, ServicePackId, compile_workspace,
    validate_exit_dag_with_pool,
};

fn build_pool() -> AssetPool {
    let yaml = r#"
proxies:
  - { name: "Exit-US", type: ss, server: us.example.com, port: 443, cipher: aes-128-gcm, password: p }
  - { name: "Other-JP", type: ss, server: jp.example.com, port: 443, cipher: aes-128-gcm, password: p }
"#;
    AssetPool::from_raw_yaml([("sub1", "Airport", yaml)]).unwrap()
}

#[test]
fn domain_wildcards_and_ip_no_resolve_compile_correctly() {
    let pool = build_pool();
    let us_node = pool.subscription("sub1").unwrap().nodes[0].to_node_ref();
    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "ex_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_node,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Candidate,
            paused: false,
            relay_pool: RelayPoolConfig::default(),
            manual_route: ManualRouteConfig::default(),
        }],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::Direct,
            layer1_claims: vec![
                Layer1Claim {
                    id: "c_wildcard".to_owned(),
                    name: "WildcardGoogle".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("*.google.com".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "ex_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c_mid_wildcard".to_owned(),
                    name: "MidWildcard".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("play.*.example.com".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "ex_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c_ip".to_owned(),
                    name: "IpClaim".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Ip("10.20.0.0/16".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "ex_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c_tg".to_owned(),
                    name: "TelegramPack".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::ServicePack(ServicePackId::Telegram),
                    target: ClaimTarget::ChainExit {
                        exit_id: "ex_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
            ],
            layer2_engine: Layer2Engine::Builtin {
                cn_direct: true,
                cn_direct_rules: Some(vec![
                    "*.internal.example".to_owned(),
                    "2001:db8::/32".to_owned(),
                    "GEOSITE,cn,DIRECT".to_owned(),
                ]),
                custom_direct: Vec::new(),
                custom_reject: Vec::new(),
                rule_sets: Vec::new(),
                subscription_policies: Vec::new(),
            },
            ..ClientRoutingConfig::default()
        },
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let rules: Vec<String> = compiled
        .config
        .get(serde_yaml_ng::Value::from("rules"))
        .unwrap()
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();

    assert!(rules.contains(&"DOMAIN-SUFFIX,google.com,_co.ex_us.sel".to_owned()));
    assert!(!rules.iter().any(|r| r.contains("DOMAIN-SUFFIX,*.google.com")));
    assert!(rules.contains(&"DOMAIN-WILDCARD,play.*.example.com,_co.ex_us.sel".to_owned()));
    assert!(rules.contains(&"IP-CIDR,10.20.0.0/16,_co.ex_us.sel,no-resolve".to_owned()));
    assert!(rules.contains(&"IP-CIDR,91.108.4.0/22,_co.ex_us.sel,no-resolve".to_owned()));
    assert!(rules.contains(&"DOMAIN-SUFFIX,internal.example,DIRECT".to_owned()));
    assert!(rules.contains(&"IP-CIDR6,2001:db8::/32,DIRECT,no-resolve".to_owned()));

    assert_eq!(
        compiled.rule_index.classify("IPCIDR", "2001:db8::/32"),
        Some("layer2_builtin")
    );
    assert_eq!(
        compiled.rule_index.classify("DomainSuffix", "google.com"),
        Some("layer1_claim")
    );
}

#[test]
fn fail_closed_and_chain_exit_rules_emit_udp_fallthrough_reject_barrier() {
    let pool = build_pool();
    let us_node = pool.subscription("sub1").unwrap().nodes[0].to_node_ref();
    let jp_node = pool.subscription("sub1").unwrap().nodes[1].to_node_ref();
    let ws = ChainWorkspaceConfig {
        chain_exits: vec![ChainExitConfig {
            id: "ex_us".to_owned(),
            display_name: "US".to_owned(),
            exit_node: us_node,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Candidate,
            paused: false,
            relay_pool: RelayPoolConfig::default(),
            manual_route: ManualRouteConfig::default(),
        }],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::Direct,
            layer1_claims: vec![
                Layer1Claim {
                    id: "c_google".to_owned(),
                    name: "Google".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("google.com".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "ex_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c_ip".to_owned(),
                    name: "CorpNet".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Ip("10.20.0.0/16".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "ex_us".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c_missing".to_owned(),
                    name: "MissingExit".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("sealed.example".to_owned()),
                    target: ClaimTarget::ChainExit {
                        exit_id: "nonexistent".to_owned(),
                    },
                    fail_policy: FailPolicy::FailClosed,
                },
                Layer1Claim {
                    id: "c_open".to_owned(),
                    name: "OpenNode".to_owned(),
                    enabled: true,
                    match_rule: ClaimMatch::Domain("open.example".to_owned()),
                    target: ClaimTarget::RegularNode { node: jp_node },
                    fail_policy: FailPolicy::FailOpen,
                },
            ],
            layer2_engine: Layer2Engine::Builtin {
                cn_direct: true,
                cn_direct_rules: Some(vec![
                    "DOMAIN-SUFFIX,builtin-exit.example,EXIT:ex_us".to_owned(),
                    "GEOSITE,cn,DIRECT".to_owned(),
                ]),
                custom_direct: Vec::new(),
                custom_reject: Vec::new(),
                rule_sets: Vec::new(),
                subscription_policies: Vec::new(),
            },
            ..ClientRoutingConfig::default()
        },
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    let rules: Vec<String> = compiled
        .config
        .get(serde_yaml_ng::Value::from("rules"))
        .unwrap()
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();

    let pos_google = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,google.com,_co.ex_us.sel")
        .unwrap();
    assert_eq!(
        rules.get(pos_google + 1).map(String::as_str),
        Some("DOMAIN-SUFFIX,google.com,REJECT")
    );

    let pos_ip = rules
        .iter()
        .position(|r| r == "IP-CIDR,10.20.0.0/16,_co.ex_us.sel,no-resolve")
        .unwrap();
    assert_eq!(
        rules.get(pos_ip + 1).map(String::as_str),
        Some("IP-CIDR,10.20.0.0/16,REJECT,no-resolve")
    );

    assert_eq!(
        rules
            .iter()
            .filter(|r| r.as_str() == "DOMAIN-SUFFIX,sealed.example,REJECT")
            .count(),
        1
    );
    assert!(!rules.iter().any(|r| r == "DOMAIN-SUFFIX,open.example,REJECT"));

    let pos_builtin = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,builtin-exit.example,_co.ex_us.sel")
        .unwrap();
    assert_eq!(
        rules.get(pos_builtin + 1).map(String::as_str),
        Some("DOMAIN-SUFFIX,builtin-exit.example,REJECT")
    );
    assert!(!rules.iter().any(|r| r == "GEOSITE,cn,REJECT"));
}

#[test]
fn manual_graph_enforces_relay_pool_max_hops() {
    let yaml = r#"
proxies:
  - { name: "Exit-US", type: ss, server: us.example.com, port: 443, cipher: aes-128-gcm, password: p }
  - { name: "Relay-A", type: ss, server: hk.example.com, port: 443, cipher: aes-128-gcm, password: p }
  - { name: "Relay-B", type: ss, server: sg.example.com, port: 443, cipher: aes-128-gcm, password: p }
  - { name: "Relay-C", type: ss, server: tw.example.com, port: 443, cipher: aes-128-gcm, password: p }
"#;
    let pool = AssetPool::from_raw_yaml([("sub1", "Airport", yaml)]).unwrap();
    let nodes = &pool.subscription("sub1").unwrap().nodes;
    let exit_node = nodes[0].to_node_ref();
    let node_a = nodes[1].to_node_ref();
    let node_b = nodes[2].to_node_ref();
    let node_c = nodes[3].to_node_ref();

    let mk_exit = |max_hops: u8, edges: Vec<ManualGraphEdge>| ChainExitConfig {
        id: "ex_us".to_owned(),
        display_name: "US".to_owned(),
        exit_node: exit_node.clone(),
        board_id: "default".to_owned(),
        direct_to_exit: DirectToExitPolicy::Candidate,
        paused: false,
        relay_pool: RelayPoolConfig {
            tier1_sources: vec![
                RelaySourceItem::Node { node: node_a.clone() },
                RelaySourceItem::Node { node: node_b.clone() },
                RelaySourceItem::Node { node: node_c.clone() },
            ],
            max_hops,
            ..RelayPoolConfig::default()
        },
        manual_route: ManualRouteConfig {
            edges,
            ..ManualRouteConfig::default()
        },
    };

    let two_hop_edges = vec![
        ManualGraphEdge {
            id: "e0".to_owned(),
            from: GraphEndpoint::Local,
            to: GraphEndpoint::Node { node: node_a.clone() },
            source_handle: None,
            target_handle: None,
            priority: ManualEdgePriority::Backup,
        },
        ManualGraphEdge {
            id: "e1".to_owned(),
            from: GraphEndpoint::Node { node: node_a.clone() },
            to: GraphEndpoint::Node { node: node_b.clone() },
            source_handle: None,
            target_handle: None,
            priority: ManualEdgePriority::Backup,
        },
        ManualGraphEdge {
            id: "e2".to_owned(),
            from: GraphEndpoint::Node { node: node_b.clone() },
            to: GraphEndpoint::Exit,
            source_handle: None,
            target_handle: None,
            priority: ManualEdgePriority::Backup,
        },
    ];
    assert!(validate_exit_dag_with_pool(&mk_exit(2, two_hop_edges.clone()), &pool).is_ok());

    let mut three_hop_edges = two_hop_edges;
    three_hop_edges.pop();
    three_hop_edges.push(ManualGraphEdge {
        id: "e3".to_owned(),
        from: GraphEndpoint::Node { node: node_b.clone() },
        to: GraphEndpoint::Node { node: node_c.clone() },
        source_handle: None,
        target_handle: None,
        priority: ManualEdgePriority::Backup,
    });
    assert!(validate_exit_dag_with_pool(&mk_exit(2, three_hop_edges.clone()), &pool).is_err());
    assert!(validate_exit_dag_with_pool(&mk_exit(3, three_hop_edges), &pool).is_ok());
}
