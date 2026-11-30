use crate::error::ChainError;
use serde_json::{Map, Value as JsonValue};
use serde_yaml_ng::{Mapping, Value};
use sha2::{Digest as _, Sha256};

pub const RESERVED_OBJECT_PREFIX: &str = "_co.";

/// Validates a proxy mapping at the YAML boundary and returns `(raw_name, entry_domain, fingerprint_hex32)`.
pub fn compute_proxy_fingerprint(source_id: &str, proxy: &Mapping) -> Result<(String, String, String), ChainError> {
    let raw_name = required_non_empty_str(source_id, proxy, "name")?;
    if raw_name.starts_with(RESERVED_OBJECT_PREFIX) {
        return Err(ChainError::InvalidProxyEntry {
            source_id: source_id.to_owned(),
            reason: format!("proxy name '{raw_name}' uses reserved prefix '{RESERVED_OBJECT_PREFIX}'"),
        });
    }

    let proxy_type = required_non_empty_str(source_id, proxy, "type")?.to_ascii_lowercase();
    let server = required_non_empty_str(source_id, proxy, "server")?;
    let entry_domain = normalize_entry_domain(&server);
    if entry_domain.is_empty() {
        return Err(ChainError::InvalidProxyEntry {
            source_id: source_id.to_owned(),
            reason: format!("proxy '{raw_name}' has empty server"),
        });
    }
    let port = parse_port(source_id, &raw_name, proxy.get("port"))?;

    let canonical_params = canonicalize_core_params(source_id, proxy)?;
    let payload = serde_json::json!({
        "type": proxy_type,
        "server": entry_domain,
        "port": port,
        "params": canonical_params,
    });
    let encoded = serde_json::to_vec(&payload).map_err(|source| ChainError::JsonBoundary {
        context: format!("canonicalizing proxy '{raw_name}'"),
        source,
    })?;

    let digest = Sha256::digest(&encoded);
    let fingerprint = hex::encode(&digest[..16]);
    Ok((raw_name, entry_domain, fingerprint))
}

#[must_use]
pub fn normalize_entry_domain(server: &str) -> String {
    let trimmed = server.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    unbracketed.to_ascii_lowercase()
}

fn required_non_empty_str(source_id: &str, map: &Mapping, key: &str) -> Result<String, ChainError> {
    let val = map
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ChainError::InvalidProxyEntry {
            source_id: source_id.to_owned(),
            reason: format!("missing or empty '{key}' field"),
        })?;
    Ok(val.to_owned())
}

fn parse_port(source_id: &str, name: &str, value: Option<&Value>) -> Result<u16, ChainError> {
    let raw = match value {
        Some(Value::Number(num)) => num.as_u64(),
        Some(Value::String(text)) => text.trim().parse::<u64>().ok(),
        _ => None,
    };
    let port = raw
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
        .ok_or_else(|| ChainError::InvalidProxyEntry {
            source_id: source_id.to_owned(),
            reason: format!("proxy '{name}' has invalid port"),
        })?;
    Ok(port)
}

fn canonicalize_core_params(source_id: &str, proxy: &Mapping) -> Result<JsonValue, ChainError> {
    let mut entries: Vec<(String, JsonValue)> = Vec::new();
    for (k, v) in proxy {
        let Some(key_str) = k.as_str() else {
            continue;
        };
        if matches!(key_str, "name" | "type" | "server" | "port" | "dialer-proxy") {
            continue;
        }
        entries.push((key_str.to_owned(), yaml_to_canonical_json(source_id, v)?));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = Map::new();
    for (k, v) in entries {
        out.insert(k, v);
    }
    Ok(JsonValue::Object(out))
}

fn yaml_to_canonical_json(source_id: &str, value: &Value) -> Result<JsonValue, ChainError> {
    match value {
        Value::Null => Ok(JsonValue::Null),
        Value::Bool(b) => Ok(JsonValue::Bool(*b)),
        Value::Number(n) => serde_json::to_value(n).map_err(|source| ChainError::JsonBoundary {
            context: format!("converting YAML number in source '{source_id}'"),
            source,
        }),
        Value::String(s) => Ok(JsonValue::String(s.clone())),
        Value::Sequence(items) => items
            .iter()
            .map(|item| yaml_to_canonical_json(source_id, item))
            .collect::<Result<Vec<_>, _>>()
            .map(JsonValue::Array),
        Value::Mapping(map) => {
            let mut pairs: Vec<(String, JsonValue)> = Vec::with_capacity(map.len());
            for (k, v) in map {
                let key = match k {
                    Value::String(s) => s.clone(),
                    other => serde_yaml_ng::to_string(other)
                        .map_err(|source| ChainError::YamlBoundary {
                            context: format!("serializing mapping key in '{source_id}'"),
                            source,
                        })?
                        .trim()
                        .to_owned(),
                };
                pairs.push((key, yaml_to_canonical_json(source_id, v)?));
            }
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            let mut obj = Map::new();
            for (k, v) in pairs {
                obj.insert(k, v);
            }
            Ok(JsonValue::Object(obj))
        }
        Value::Tagged(tagged) => yaml_to_canonical_json(source_id, &tagged.value),
    }
}
