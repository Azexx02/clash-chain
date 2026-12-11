use super::{CmdResult, StringifyErr as _, coded_error, proxy_aware_error};
use crate::config::dns::{ProfileDnsSettings, dns_override_source};
use crate::config::profiles::{PROFILE_WRITE_LOCK, current_mapping};
use crate::config::{Config, MixedPort, mihomo_yaml};
use crate::constants;
use crate::core::notify::{Refresh, announce};
use crate::core::{CoreManager, handle::Handle, manager::RunningMode};
use crate::utils::dirs;
use clash_verge_draft::DraftTransaction;
use clash_verge_logging::{Type, logging};
use serde_json::Value;
use std::time::Duration;
use tokio::fs;

const DEFAULT_DNS_OVERRIDE_YAML: &str = "\
enable: true
ipv6: false
enhanced-mode: redir-host
respect-rules: true
default-nameserver:
  - 223.5.5.5
  - 119.29.29.29
nameserver:
  - https://1.1.1.1/dns-query
  - https://8.8.8.8/dns-query
nameserver-policy:
  'geosite:cn,private':
    - https://dns.alidns.com/dns-query
    - https://doh.pub/dns-query
direct-nameserver:
  - 223.5.5.5
  - 119.29.29.29
proxy-server-nameserver:
  - 223.5.5.5
  - 119.29.29.29
";

#[derive(Debug, Clone, Default, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct IpInfoView {
    pub ip: String,
    pub country_code: String,
    pub country: String,
    pub region: String,
    pub city: String,
    pub isp: String,
    pub org: String,
    pub asn: u32,
    pub timezone: String,
    pub longitude: f64,
    pub latitude: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeTrafficSnapshot {
    pub upload_total: u64,
    pub download_total: u64,
    pub active_connections: u32,
    pub memory_bytes: u64,
    pub core_running: bool,
}

enum GeoProvider {
    Sb,
    WhoIs,
    ApiIs,
    ApiCo,
}

const GEO_PROVIDERS: [(&str, GeoProvider); 5] = [
    ("https://api-ipv4.ip.sb/geoip", GeoProvider::Sb),
    ("https://ipwho.is/", GeoProvider::WhoIs),
    ("https://api.ipapi.is/", GeoProvider::ApiIs),
    ("https://ipapi.co/json", GeoProvider::ApiCo),
    ("https://api.ip.sb/geoip", GeoProvider::Sb),
];

fn json_at<'a>(mut cur: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    for key in keys {
        cur = cur.get(*key)?;
    }
    Some(cur)
}

fn str_at(v: &Value, keys: &[&str]) -> String {
    json_at(v, keys)
        .and_then(Value::as_str)
        .map_or_default(str::trim)
        .to_owned()
}

fn f64_at(v: &Value, keys: &[&str]) -> f64 {
    json_at(v, keys)
        .and_then(|c| c.as_f64().or_else(|| c.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(0.0)
}

fn u32_at(v: &Value, keys: &[&str]) -> u32 {
    json_at(v, keys)
        .and_then(|c| {
            c.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .or_else(|| c.as_str().and_then(|s| s.trim_start_matches("AS").parse().ok()))
        })
        .unwrap_or(0)
}

fn parse_geoip(provider: &GeoProvider, json: &Value) -> Option<IpInfoView> {
    let ip = str_at(json, &["ip"]);
    if ip.is_empty() {
        return None;
    }
    Some(match provider {
        GeoProvider::Sb => IpInfoView {
            ip,
            country_code: str_at(json, &["country_code"]),
            country: str_at(json, &["country"]),
            region: str_at(json, &["region"]),
            city: str_at(json, &["city"]),
            isp: {
                let s = str_at(json, &["isp"]);
                if s.is_empty() {
                    str_at(json, &["organization"])
                } else {
                    s
                }
            },
            org: str_at(json, &["asn_organization"]),
            asn: u32_at(json, &["asn"]),
            timezone: str_at(json, &["timezone"]),
            longitude: f64_at(json, &["longitude"]),
            latitude: f64_at(json, &["latitude"]),
        },
        GeoProvider::WhoIs => {
            if json.get("success").and_then(Value::as_bool) == Some(false) {
                return None;
            }
            IpInfoView {
                ip,
                country_code: str_at(json, &["country_code"]),
                country: str_at(json, &["country"]),
                region: str_at(json, &["region"]),
                city: str_at(json, &["city"]),
                isp: str_at(json, &["connection", "isp"]),
                org: str_at(json, &["connection", "org"]),
                asn: u32_at(json, &["connection", "asn"]),
                timezone: str_at(json, &["timezone", "id"]),
                longitude: f64_at(json, &["longitude"]),
                latitude: f64_at(json, &["latitude"]),
            }
        }
        GeoProvider::ApiIs => IpInfoView {
            ip,
            country_code: str_at(json, &["location", "country_code"]),
            country: str_at(json, &["location", "country"]),
            region: str_at(json, &["location", "state"]),
            city: str_at(json, &["location", "city"]),
            isp: str_at(json, &["company", "name"]),
            org: str_at(json, &["asn", "org"]),
            asn: u32_at(json, &["asn", "asn"]),
            timezone: str_at(json, &["location", "timezone"]),
            longitude: f64_at(json, &["location", "longitude"]),
            latitude: f64_at(json, &["location", "latitude"]),
        },
        GeoProvider::ApiCo => IpInfoView {
            ip,
            country_code: str_at(json, &["country_code"]),
            country: str_at(json, &["country_name"]),
            region: str_at(json, &["region"]),
            city: str_at(json, &["city"]),
            isp: str_at(json, &["org"]),
            org: str_at(json, &["org"]),
            asn: u32_at(json, &["asn"]),
            timezone: str_at(json, &["timezone"]),
            longitude: f64_at(json, &["longitude"]),
            latitude: f64_at(json, &["latitude"]),
        },
    })
}

async fn resolve_live_proxy() -> CmdResult<reqwest::Proxy> {
    let port = MixedPort::effective().await;
    let runtime = Config::runtime().await.latest_arc();
    let cfg = runtime.config.as_ref();
    let allow_lan = cfg
        .and_then(|m| m.get("allow-lan"))
        .and_then(serde_yaml_ng::Value::as_bool)
        .unwrap_or(false);
    let raw_bind = cfg
        .and_then(|m| m.get("bind-address"))
        .and_then(serde_yaml_ng::Value::as_str)
        .map_or("", str::trim);
    let inner = raw_bind.trim_matches(|c| c == '[' || c == ']');
    let norm = inner.to_ascii_lowercase();
    let is_ipv6 = norm.contains(':');
    let is_v6_wild = is_ipv6 && norm.split(':').filter(|s| !s.is_empty()).all(|s| s == "0");
    let is_wild = norm == "*" || norm == "0.0.0.0" || is_v6_wild;
    let host = if !allow_lan || inner.is_empty() || is_wild || norm == "localhost" {
        if allow_lan && is_v6_wild { "[::1]" } else { "127.0.0.1" }.to_owned()
    } else if is_ipv6 {
        format!("[{inner}]")
    } else {
        inner.to_owned()
    };

    let mut proxy = reqwest::Proxy::all(format!("http://{host}:{port}")).stringify_err()?;
    if let Some((user, pass)) = cfg
        .and_then(|m| m.get("authentication"))
        .and_then(serde_yaml_ng::Value::as_sequence)
        .and_then(|seq| seq.first())
        .and_then(serde_yaml_ng::Value::as_str)
        .and_then(|entry| entry.split_once(':'))
    {
        proxy = proxy.basic_auth(user, pass);
    }
    Ok(proxy)
}

#[tauri::command]
#[specta::specta]
pub async fn get_ip_info() -> CmdResult<IpInfoView> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .user_agent("clash-chain/1.0");
    if !matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
        builder = builder.proxy(resolve_live_proxy().await?);
    }
    let client = builder.build().stringify_err()?;
    let mut last_err = String::from("no GeoIP provider available");

    for (url, provider) in &GEO_PROVIDERS {
        let resp = match client.get(*url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("{url} returned HTTP {}", r.status());
                continue;
            }
            Err(err) => {
                last_err = format!("{url}: {err}");
                continue;
            }
        };
        if let Ok(json) = resp.json::<Value>().await
            && let Some(info) = parse_geoip(provider, &json)
        {
            return Ok(info);
        }
        last_err = format!("{url} returned invalid payload");
    }

    Err(coded_error("IP_INFO_FAILED", last_err))
}

#[tauri::command]
#[specta::specta]
pub async fn get_runtime_traffic_snapshot() -> CmdResult<RuntimeTrafficSnapshot> {
    if matches!(*CoreManager::global().get_running_mode(), RunningMode::NotRunning) {
        super::dashboard_memory::reset_core_memory_stream().await;
        return Ok(RuntimeTrafficSnapshot::default());
    }
    let conns = Handle::mihomo().get_connections().await.stringify_err()?;
    let active_connections = conns
        .connections
        .as_ref()
        .and_then(|list| u32::try_from(list.len()).ok())
        .unwrap_or(u32::MAX);
    let memory_bytes = super::dashboard_memory::read_core_memory_bytes(conns.memory).await;
    Ok(RuntimeTrafficSnapshot {
        upload_total: conns.upload_total,
        download_total: conns.download_total,
        active_connections,
        memory_bytes,
        core_running: true,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn set_global_dns_override(enabled: bool) -> CmdResult<bool> {
    let dns_path = dirs::app_home_dir().stringify_err()?.join(constants::files::DNS_CONFIG);
    if enabled && !dns_path.exists() {
        fs::write(&dns_path, DEFAULT_DNS_OVERRIDE_YAML).await.stringify_err()?;
    }

    let _profile_write = PROFILE_WRITE_LOCK.lock().await;
    let _config_write = Config::lock_config_write().await;
    let profiles = Config::profiles().await.data_arc();
    let current_uid = profiles.current.clone();
    let source = if let Some(uid) = current_uid.as_ref()
        && let Ok(mapping) = current_mapping(&profiles).await
    {
        dns_override_source(uid, &mapping).unwrap_or(None)
    } else {
        None
    };

    let verge = Config::verge().await;
    let transaction = DraftTransaction::begin(vec![&verge]).stringify_err()?;
    verge.edit_draft(|draft| {
        draft.enable_dns_settings = Some(enabled);
        if let Some(uid) = current_uid.as_ref() {
            draft.profile_dns_settings.insert(
                uid.clone(),
                ProfileDnsSettings {
                    enabled,
                    confirmation: if enabled { source.clone() } else { None },
                },
            );
        }
    });
    CoreManager::global()
        .update_config_checked()
        .await
        .map_err(|error| proxy_aware_error(&error))?;
    transaction.commit();
    let save_res = verge.data_arc().save_file().await;
    announce(Refresh::Verge);
    announce(Refresh::Clash);
    save_res.stringify_err()?;
    Ok(enabled)
}

#[tauri::command]
#[specta::specta]
pub async fn save_dns_config_yaml(content: String) -> CmdResult {
    let mapping = serde_yaml_ng::from_str::<serde_yaml_ng::Mapping>(&content).stringify_err()?;
    let yaml_str = mihomo_yaml::serialize_for_export(&mapping).stringify_err()?;
    let dns_path = dirs::app_home_dir().stringify_err()?.join(constants::files::DNS_CONFIG);
    fs::write(&dns_path, yaml_str).await.stringify_err()?;
    logging!(info, Type::Config, "DNS YAML config saved to {dns_path:?}");

    let current_uid = Config::profiles().await.data_arc().current.clone().unwrap_or_default();
    let dns_active = Config::verge().await.data_arc().dns_settings_for(&current_uid).enabled;
    if dns_active {
        CoreManager::global()
            .update_config_checked()
            .await
            .map_err(|error| proxy_aware_error(&error))?;
        Handle::refresh_clash();
    }
    Ok(())
}
