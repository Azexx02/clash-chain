#![allow(clippy::unwrap_used, clippy::expect_used)]

use chain_outbound::dns::{build_managed_dns, build_managed_sniffer};
use chain_outbound::{AssetPool, ChainWorkspaceConfig, compile_workspace};
use serde_yaml_ng::Value;

#[test]
fn managed_dns_uses_clean_overseas_doh_and_domestic_policy() {
    let dns = build_managed_dns(&AssetPool::default());
    assert_eq!(dns.get("enable").and_then(Value::as_bool), Some(true));
    assert_eq!(dns.get("ipv6").and_then(Value::as_bool), Some(false));
    assert_eq!(dns.get("enhanced-mode").and_then(Value::as_str), Some("redir-host"));
    assert_eq!(dns.get("respect-rules").and_then(Value::as_bool), Some(true));

    let nameserver: Vec<&str> = dns
        .get("nameserver")
        .and_then(Value::as_sequence)
        .expect("nameserver sequence")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(
        nameserver,
        vec!["https://1.1.1.1/dns-query", "https://8.8.8.8/dns-query"]
    );
    assert!(!nameserver.iter().any(|s| s.contains("alidns") || s.contains("doh.pub")));

    let policy = dns
        .get("nameserver-policy")
        .and_then(Value::as_mapping)
        .expect("nameserver-policy mapping");
    let cn_servers: Vec<&str> = policy
        .get("geosite:cn,private")
        .and_then(Value::as_sequence)
        .expect("geosite:cn,private policy servers")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(
        cn_servers,
        vec!["https://dns.alidns.com/dns-query", "https://doh.pub/dns-query"]
    );

    for key in ["default-nameserver", "direct-nameserver", "proxy-server-nameserver"] {
        let list = dns.get(key).and_then(Value::as_sequence);
        assert!(list.is_some(), "{key} must be present");
        assert!(list.is_some_and(|seq| !seq.is_empty()), "{key} must not be empty");
    }
}

#[test]
fn managed_sniffer_enables_http_tls_and_quic_recovery() {
    let sniffer = build_managed_sniffer();
    assert_eq!(sniffer.get("enable").and_then(Value::as_bool), Some(true));
    assert_eq!(sniffer.get("force-dns-mapping").and_then(Value::as_bool), Some(true));
    assert_eq!(sniffer.get("parse-pure-ip").and_then(Value::as_bool), Some(true));
    assert_eq!(sniffer.get("override-destination").and_then(Value::as_bool), Some(true));

    let protocols = sniffer
        .get("sniff")
        .and_then(Value::as_mapping)
        .expect("sniff protocols mapping");
    assert!(protocols.get("HTTP").and_then(Value::as_mapping).is_some());
    assert!(protocols.get("TLS").and_then(Value::as_mapping).is_some());
    assert!(protocols.get("QUIC").and_then(Value::as_mapping).is_some());

    let skip_domain: Vec<&str> = sniffer
        .get("skip-domain")
        .and_then(Value::as_sequence)
        .expect("skip-domain sequence")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(skip_domain, vec!["Mijia Cloud", "+.push.apple.com"]);
}

#[test]
fn compile_workspace_emits_managed_dns_and_sniffer() {
    let compiled = compile_workspace(&ChainWorkspaceConfig::default(), &AssetPool::default(), 17899).unwrap();
    let dns = compiled
        .config
        .get("dns")
        .and_then(Value::as_mapping)
        .expect("compiled config must emit dns");
    assert!(dns.get("nameserver-policy").and_then(Value::as_mapping).is_some());
    let sniffer = compiled
        .config
        .get("sniffer")
        .and_then(Value::as_mapping)
        .expect("compiled config must emit sniffer");
    assert_eq!(sniffer.get("enable").and_then(Value::as_bool), Some(true));
}
