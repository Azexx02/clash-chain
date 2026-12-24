use super::dashboard::IpInfoView;
use serde_json::Value;

pub(super) enum GeoProvider {
    Sb,
    WhoIs,
    ApiIs,
    ApiCo,
}

pub(super) const GEO_PROVIDERS: [(&str, GeoProvider); 5] = [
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

pub(super) fn parse_geoip(provider: &GeoProvider, json: &Value) -> Option<IpInfoView> {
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
