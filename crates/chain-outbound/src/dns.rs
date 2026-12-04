use crate::asset::AssetPool;
use serde_yaml_ng::{Mapping, Value};

#[must_use]
pub fn build_managed_dns(_pool: &AssetPool) -> Mapping {
    let mut dns = Mapping::new();
    dns.insert(Value::from("enable"), Value::from(true));
    dns.insert(Value::from("ipv6"), Value::from(false));
    dns.insert(Value::from("enhanced-mode"), Value::from("redir-host"));
    dns.insert(Value::from("respect-rules"), Value::from(true));
    dns.insert(
        Value::from("default-nameserver"),
        seq_str(&["223.5.5.5", "119.29.29.29"]),
    );
    dns.insert(
        Value::from("nameserver"),
        seq_str(&["https://1.1.1.1/dns-query", "https://8.8.8.8/dns-query"]),
    );

    let mut policy = Mapping::new();
    policy.insert(
        Value::from("geosite:cn,private"),
        seq_str(&["https://dns.alidns.com/dns-query", "https://doh.pub/dns-query"]),
    );
    dns.insert(Value::from("nameserver-policy"), Value::Mapping(policy));

    dns.insert(
        Value::from("direct-nameserver"),
        seq_str(&["223.5.5.5", "119.29.29.29"]),
    );
    // mihomo requires non-empty proxy-server-nameserver whenever respect-rules is true.
    dns.insert(
        Value::from("proxy-server-nameserver"),
        seq_str(&["223.5.5.5", "119.29.29.29"]),
    );
    dns
}

#[must_use]
pub fn build_managed_sniffer() -> Mapping {
    let mut http = Mapping::new();
    http.insert(
        Value::from("ports"),
        Value::Sequence(vec![Value::from(80_u64), Value::from("8080-8880")]),
    );
    http.insert(Value::from("override-destination"), Value::from(true));

    let mut tls = Mapping::new();
    tls.insert(
        Value::from("ports"),
        Value::Sequence(vec![Value::from(443_u64), Value::from(8443_u64)]),
    );

    let mut quic = Mapping::new();
    quic.insert(
        Value::from("ports"),
        Value::Sequence(vec![Value::from(443_u64), Value::from(8443_u64)]),
    );

    let mut sniff = Mapping::new();
    sniff.insert(Value::from("HTTP"), Value::Mapping(http));
    sniff.insert(Value::from("TLS"), Value::Mapping(tls));
    sniff.insert(Value::from("QUIC"), Value::Mapping(quic));

    let mut sniffer = Mapping::new();
    sniffer.insert(Value::from("enable"), Value::from(true));
    sniffer.insert(Value::from("force-dns-mapping"), Value::from(true));
    sniffer.insert(Value::from("parse-pure-ip"), Value::from(true));
    sniffer.insert(Value::from("override-destination"), Value::from(true));
    sniffer.insert(Value::from("sniff"), Value::Mapping(sniff));
    sniffer.insert(
        Value::from("skip-domain"),
        seq_str(&["Mijia Cloud", "+.push.apple.com"]),
    );
    sniffer
}

fn seq_str(items: &[&str]) -> Value {
    Value::Sequence(items.iter().map(|s| Value::from(*s)).collect())
}
