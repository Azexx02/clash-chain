use chain_outbound::{
    AssetPool, ChainExitConfig, ChainWorkspaceConfig, ClientRoutingConfig, CustomProxyGroup, CustomProxyGroupType,
    DirectToExitPolicy, Layer2Engine, ManualRouteConfig, OutboundTarget, RelayPoolConfig, RoutingMode,
    compile_workspace, source_group_target_name,
};

fn build_sub_with_streaming() -> AssetPool {
    let yaml = r#"
proxies:
  - { name: "US-Node", type: ss, server: us.example.com, port: 443, cipher: aes-128-gcm, password: p }
  - { name: "JP-Node", type: ss, server: jp.example.com, port: 443, cipher: aes-128-gcm, password: p }
proxy-groups:
  - { name: "Streaming", type: select, proxies: ["US-Node"] }
"#;
    AssetPool::from_raw_yaml([("sub1", "Airport", yaml)]).unwrap()
}

fn make_exit(id: &str, name: &str, node: chain_outbound::NodeRef) -> ChainExitConfig {
    ChainExitConfig {
        id: id.to_owned(),
        display_name: name.to_owned(),
        exit_node: node,
        board_id: "default".to_owned(),
        direct_to_exit: DirectToExitPolicy::Candidate,
        paused: false,
        relay_pool: RelayPoolConfig::default(),
        manual_route: ManualRouteConfig::default(),
    }
}

#[test]
fn cn_direct_rules_resolve_exits_groups_nodes_and_fallback_alerts() {
    let pool = build_sub_with_streaming();
    let us_node = pool.subscription("sub1").unwrap().nodes[0].to_node_ref();
    let jp_phys = &pool.subscription("sub1").unwrap().nodes[1];
    let jp_ref = jp_phys.to_node_ref();

    let ws = ChainWorkspaceConfig {
        custom_groups: vec![CustomProxyGroup {
            id: "cg_alt".to_owned(),
            name: "AltGroup".to_owned(),
            group_type: CustomProxyGroupType::UrlTest,
            members: vec![jp_ref.clone()],
            exit_ids: vec!["ex_cg".to_owned()],
            url: "https://cp.cloudflare.com/generate_204".to_owned(),
            interval: 300,
        }],
        chain_exits: vec![
            make_exit("ex_one", "Exit-One", us_node.clone()),
            make_exit("ex_cg", "Exit-CG", us_node),
        ],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::Direct,
            layer2_engine: Layer2Engine::Builtin {
                cn_direct: true,
                cn_direct_rules: Some(vec![
                    "DOMAIN-SUFFIX,exit.example,EXIT:ex_one".to_owned(),
                    "IP-CIDR,8.8.8.0/24,CG:cg_alt,no-resolve".to_owned(),
                    "PROCESS-NAME,WeChat.exe,SG:sub1/Streaming".to_owned(),
                    format!("DOMAIN,node.example,NODE:sub1:{}", jp_ref.fingerprint),
                    "DOMAIN,missing.example,EXIT:does_not_exist".to_owned(),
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
    assert!(compiled.active_exit_ids.contains("ex_one"));
    assert!(compiled.active_exit_ids.contains("ex_cg"));
    assert!(compiled.alerts.iter().any(|a| a.code == "LAYER2_TARGET_FALLBACK"));

    let sg_name = source_group_target_name("sub1", "Streaming");
    let has_sg = compiled
        .config
        .get("proxy-groups")
        .and_then(|v| v.as_sequence())
        .unwrap()
        .iter()
        .filter_map(|g| g.get("name").and_then(|v| v.as_str()))
        .any(|name| name == sg_name);
    assert!(has_sg);

    let rules: Vec<&str> = compiled
        .config
        .get("rules")
        .and_then(|v| v.as_sequence())
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(rules.contains(&"DOMAIN-SUFFIX,exit.example,_co.ex_one.sel"));
    assert!(rules.contains(&"IP-CIDR,8.8.8.0/24,_co.cg.cg_alt,no-resolve"));
    assert!(rules.contains(&format!("PROCESS-NAME,WeChat.exe,{sg_name}").as_str()));
    assert!(rules.contains(&format!("DOMAIN,node.example,{}", jp_phys.effective_proxy_name()).as_str()));
    assert!(rules.contains(&"DOMAIN,missing.example,_co.default_outbound"));
}
