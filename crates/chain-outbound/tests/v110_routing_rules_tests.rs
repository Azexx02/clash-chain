use chain_outbound::{
    AssetPool, ChainExitConfig, ChainWorkspaceConfig, ClaimMatch, ClaimTarget, ClientRoutingConfig, CustomProxyGroup,
    CustomProxyGroupType, DirectToExitPolicy, FailPolicy, Layer1Claim, Layer2Engine, ManualRouteConfig, OutboundTarget,
    RelayPoolConfig, RoutineRuleTarget, RoutingMode, RuleSetBehavior, RuleSetConfig, RuleSetFormat, ServicePackId,
    SubGroupRulePolicy, SubscriptionRulePolicy, compile_workspace, default_cn_direct_rules, preview_extracted_rules,
    rule_set_provider_name,
};

fn make_rule_set(
    id: &str,
    name: &str,
    url: &str,
    behavior: RuleSetBehavior,
    target: RoutineRuleTarget,
) -> RuleSetConfig {
    RuleSetConfig {
        id: id.to_owned(),
        name: name.to_owned(),
        enabled: true,
        url: url.to_owned(),
        behavior,
        format: RuleSetFormat::Mrs,
        target,
        interval: 86_400,
    }
}

fn build_sub_with_rules() -> AssetPool {
    let yaml = r#"
proxies:
  - { name: "US-Node", type: ss, server: us.example.com, port: 443, cipher: aes-128-gcm, password: p }
  - { name: "JP-Node", type: ss, server: jp.example.com, port: 443, cipher: aes-128-gcm, password: p }
proxy-groups:
  - { name: "Proxy", type: select, proxies: ["US-Node", "JP-Node"] }
  - { name: "Streaming", type: select, proxies: ["US-Node"] }
  - { name: "AdBlock", type: select, proxies: ["REJECT"] }
rules:
  - "DOMAIN-SUFFIX,doubleclick.net,AdBlock"
  - "DOMAIN-SUFFIX,bilibili.com,DIRECT"
  - "DOMAIN-SUFFIX,netflix.com,Streaming"
  - "DOMAIN,direct-jp.example.com,JP-Node"
  - "DOMAIN-SUFFIX,overseas.example.com,Proxy"
  - "RULE-SET,provider_ads,REJECT"
  - "MATCH,Proxy"
"#;
    AssetPool::from_raw_yaml([("sub1", "Airport", yaml)]).unwrap()
}

#[test]
fn domain_only_cn_fallback_and_4bucket_extraction_defaults() {
    let cn_defaults = default_cn_direct_rules();
    assert_eq!(
        cn_defaults,
        vec![
            "GEOSITE,private,DIRECT".to_owned(),
            "GEOSITE,apple-cn,DIRECT".to_owned(),
            "GEOSITE,microsoft@cn,DIRECT".to_owned(),
            "GEOSITE,steam@cn,DIRECT".to_owned(),
            "GEOSITE,category-games@cn,DIRECT".to_owned(),
            "GEOSITE,cn,DIRECT".to_owned(),
        ]
    );
    assert!(!cn_defaults.iter().any(|r| r.contains("GEOIP,CN")));

    let pool = build_sub_with_rules();
    let sub = pool.subscription("sub1").unwrap();
    let preview = preview_extracted_rules(sub, 100);
    assert_eq!(preview.summary.reject_count, 1);
    assert_eq!(preview.summary.direct_count, 1);
    assert_eq!(preview.summary.specialized_groups.len(), 1);
    assert_eq!(preview.summary.specialized_groups[0].group_name, "Streaming");
    assert_eq!(preview.summary.source_node_count, 1);
    assert_eq!(preview.summary.generic_main_group.as_deref(), Some("Proxy"));
    assert_eq!(preview.summary.generic_proxy_count, 1);
    assert_eq!(preview.summary.skipped_count, 2);
}

#[test]
fn four_phase_action_priority_custom_group_default_and_rule_index_attribution() {
    let pool = build_sub_with_rules();
    let us_node = pool.subscription("sub1").unwrap().nodes[0].to_node_ref();
    let jp_node = pool.subscription("sub1").unwrap().nodes[1].to_node_ref();

    let ws = ChainWorkspaceConfig {
        custom_groups: vec![CustomProxyGroup {
            id: "cg_main".to_owned(),
            name: "MainGroup".to_owned(),
            group_type: CustomProxyGroupType::UrlTest,
            members: vec![jp_node],
            exit_ids: vec!["ex_us".to_owned()],
            url: "https://cp.cloudflare.com/generate_204".to_owned(),
            interval: 300,
        }],
        chain_exits: vec![ChainExitConfig {
            id: "ex_us".to_owned(),
            display_name: "US-Fixed".to_owned(),
            exit_node: us_node,
            board_id: "default".to_owned(),
            direct_to_exit: DirectToExitPolicy::Candidate,
            paused: false,
            relay_pool: RelayPoolConfig::default(),
            manual_route: ManualRouteConfig::default(),
        }],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::CustomGroup {
                group_id: "cg_main".to_owned(),
            },
            layer1_claims: vec![Layer1Claim {
                id: "c1".to_owned(),
                name: "OpenAI-Fixed".to_owned(),
                enabled: true,
                match_rule: ClaimMatch::ServicePack(ServicePackId::OpenAi),
                target: ClaimTarget::ChainExit {
                    exit_id: "ex_us".to_owned(),
                },
                fail_policy: FailPolicy::FailClosed,
            }],
            layer2_engine: Layer2Engine::Builtin {
                cn_direct: true,
                cn_direct_rules: None,
                custom_direct: vec!["corp.local".to_owned()],
                custom_reject: vec!["tracker.bad.example".to_owned()],
                rule_sets: Vec::new(),
                subscription_policies: vec![SubscriptionRulePolicy {
                    source_id: "sub1".to_owned(),
                    enabled: true,
                    enable_direct: true,
                    enable_reject: true,
                    specialized_groups: vec![SubGroupRulePolicy {
                        group_name: "Streaming".to_owned(),
                        enabled: true,
                        target: RoutineRuleTarget::DefaultOutbound,
                    }],
                    generic_main_enabled: false,
                    generic_main_target: RoutineRuleTarget::DefaultOutbound,
                }],
            },
            ..ClientRoutingConfig::default()
        },
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    assert!(compiled.active_exit_ids.contains("ex_us"));

    let rules: Vec<String> = compiled
        .config
        .get(serde_yaml_ng::Value::from("rules"))
        .unwrap()
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();

    let pos_l1 = rules
        .iter()
        .position(|r| r.starts_with("DOMAIN-SUFFIX,openai.com,"))
        .unwrap();
    let pos_custom_reject = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,tracker.bad.example,REJECT")
        .unwrap();
    let pos_sub_reject = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,doubleclick.net,REJECT")
        .unwrap();
    let pos_sub_direct = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,bilibili.com,DIRECT")
        .unwrap();
    let pos_sub_stream = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,netflix.com,_co.default_outbound")
        .unwrap();
    let pos_cn = rules.iter().position(|r| r == "GEOSITE,cn,DIRECT").unwrap();

    assert!(pos_l1 < pos_custom_reject);
    assert!(pos_custom_reject < pos_sub_reject);
    assert!(pos_sub_reject < pos_sub_direct);
    assert!(pos_sub_direct < pos_sub_stream);
    assert!(pos_sub_stream < pos_cn);
    assert!(!rules.iter().any(|r| r.contains("overseas.example.com")));
    assert!(!rules.iter().any(|r| r.starts_with("GEOIP,CN,")));

    assert_eq!(
        compiled.rule_index.classify("DomainSuffix", "openai.com"),
        Some("layer1_claim")
    );
    assert_eq!(
        compiled.rule_index.classify("DomainSuffix", "netflix.com"),
        Some("layer2_subscription")
    );
    assert_eq!(rules.iter().filter(|r| r.contains("netflix.com")).count(), 1);
    assert_eq!(compiled.rule_index.classify("Geosite", "cn"), Some("layer2_builtin"));
    // Unrelated DomainSuffix no longer false-positives as Layer1 ServicePack.
    assert_eq!(
        compiled.rule_index.classify("DomainSuffix", "random-unlisted.example"),
        None
    );
}

#[test]
fn rule_sets_emit_mihomo_providers_phase_order_and_attribution() {
    let pool = build_sub_with_rules();
    let us_node = pool.subscription("sub1").unwrap().nodes[0].to_node_ref();
    let ws = ChainWorkspaceConfig {
        custom_groups: vec![CustomProxyGroup {
            id: "cg_main".to_owned(),
            name: "MainGroup".to_owned(),
            group_type: CustomProxyGroupType::UrlTest,
            members: vec![us_node],
            exit_ids: Vec::new(),
            url: "https://cp.cloudflare.com/generate_204".to_owned(),
            interval: 300,
        }],
        routing: ClientRoutingConfig {
            mode: RoutingMode::Rule,
            default_outbound: OutboundTarget::Direct,
            layer2_engine: Layer2Engine::Builtin {
                cn_direct: true,
                cn_direct_rules: Some(vec![
                    "DOMAIN-SUFFIX,alias.example,DEFAULT".to_owned(),
                    "GEOSITE,cn,DIRECT".to_owned(),
                ]),
                custom_direct: Vec::new(),
                custom_reject: vec!["bad.custom.example".to_owned()],
                rule_sets: vec![
                    make_rule_set(
                        "ads",
                        "Ads",
                        "https://example.com/ads.mrs",
                        RuleSetBehavior::Domain,
                        RoutineRuleTarget::Reject,
                    ),
                    make_rule_set(
                        "priv",
                        "Private",
                        "https://example.com/private.mrs",
                        RuleSetBehavior::Domain,
                        RoutineRuleTarget::Direct,
                    ),
                    make_rule_set(
                        "tg_ip",
                        "Telegram IP",
                        "https://example.com/tg.mrs",
                        RuleSetBehavior::Ipcidr,
                        RoutineRuleTarget::CustomGroup {
                            group_id: "cg_main".to_owned(),
                        },
                    ),
                    make_rule_set(
                        "invalid_url",
                        "BadURL",
                        "ftp://bad.example.com/r.mrs",
                        RuleSetBehavior::Domain,
                        RoutineRuleTarget::Reject,
                    ),
                ],
                subscription_policies: vec![SubscriptionRulePolicy {
                    source_id: "sub1".to_owned(),
                    enabled: true,
                    enable_direct: false,
                    enable_reject: true,
                    specialized_groups: Vec::new(),
                    generic_main_enabled: false,
                    generic_main_target: RoutineRuleTarget::DefaultOutbound,
                }],
            },
            ..ClientRoutingConfig::default()
        },
        ..ChainWorkspaceConfig::default()
    };

    let compiled = compile_workspace(&ws, &pool, 17899).unwrap();
    assert!(compiled.alerts.iter().any(|a| a.code == "INVALID_RULESET_URL"));

    let providers = compiled
        .config
        .get(serde_yaml_ng::Value::from("rule-providers"))
        .and_then(serde_yaml_ng::Value::as_mapping)
        .unwrap();
    let ads_key = rule_set_provider_name("ads");
    let tg_key = rule_set_provider_name("tg_ip");
    assert!(providers.contains_key(ads_key.as_str()));
    assert!(providers.contains_key(tg_key.as_str()));
    assert!(!providers.contains_key(rule_set_provider_name("invalid_url").as_str()));
    let ads_map = providers.get(ads_key.as_str()).unwrap().as_mapping().unwrap();
    assert_eq!(ads_map.get("type").and_then(|v| v.as_str()), Some("http"));
    assert_eq!(ads_map.get("format").and_then(|v| v.as_str()), Some("mrs"));
    assert_eq!(ads_map.get("behavior").and_then(|v| v.as_str()), Some("domain"));

    let rules: Vec<String> = compiled
        .config
        .get(serde_yaml_ng::Value::from("rules"))
        .unwrap()
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();

    let pos_custom_reject = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,bad.custom.example,REJECT")
        .unwrap();
    let pos_rs_reject = rules
        .iter()
        .position(|r| r == &format!("RULE-SET,{ads_key},REJECT"))
        .unwrap();
    let pos_sub_reject = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,doubleclick.net,REJECT")
        .unwrap();
    let pos_rs_direct = rules
        .iter()
        .position(|r| r == &format!("RULE-SET,{},DIRECT", rule_set_provider_name("priv")))
        .unwrap();
    let pos_rs_proxy = rules
        .iter()
        .position(|r| r == &format!("RULE-SET,{tg_key},_co.cg.cg_main,no-resolve"))
        .unwrap();
    let pos_cn = rules.iter().position(|r| r == "GEOSITE,cn,DIRECT").unwrap();
    let pos_alias = rules
        .iter()
        .position(|r| r == "DOMAIN-SUFFIX,alias.example,_co.default_outbound")
        .unwrap();

    assert!(pos_custom_reject < pos_rs_reject);
    assert!(pos_rs_reject < pos_sub_reject);
    assert!(pos_sub_reject < pos_rs_direct);
    assert!(pos_rs_direct < pos_rs_proxy);
    assert!(pos_rs_proxy < pos_alias);
    assert!(pos_alias < pos_cn);
    assert_eq!(
        compiled.rule_index.classify("RuleSet", &ads_key),
        Some("layer2_ruleset")
    );
    assert_eq!(compiled.rule_index.classify("RuleSet", &tg_key), Some("layer2_ruleset"));
}
