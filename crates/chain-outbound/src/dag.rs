use crate::asset::AssetPool;
use crate::error::ChainError;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::model::{ChainExitConfig, ManualPathSpec, NodeRef, RelayTierMode};
use crate::prune::expand_sources;
use crate::telemetry::PathOrigin;
use sha2::{Digest as _, Sha256};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledPath {
    pub path_id: String,
    pub exit_id: String,
    pub obj_name: String,
    pub helper_r2_obj_name: Option<String>,
    pub origin: PathOrigin,
    pub hops: Vec<NodeRef>,
    pub entry_domain: String,
}

pub fn validate_exit_dag(exit: &ChainExitConfig) -> Result<(), ChainError> {
    if !is_valid_exit_id(&exit.id) {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: "exit id must be non-empty ASCII alphanumeric, '-' or '_'".to_owned(),
        });
    }
    if exit.display_name.trim().is_empty() || exit.display_name.starts_with(RESERVED_OBJECT_PREFIX) {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: "exit display name cannot be empty or start with reserved prefix".to_owned(),
        });
    }
    if let Some(primary) = &exit.manual_route.primary {
        validate_manual_path(exit, primary, "primary")?;
    }
    for (idx, backup) in exit.manual_route.backups.iter().enumerate() {
        validate_manual_path(exit, backup, &format!("backup B{}", idx + 1))?;
    }
    Ok(())
}

pub fn validate_exit_dag_with_pool(exit: &ChainExitConfig, pool: &AssetPool) -> Result<(), ChainError> {
    validate_exit_dag(exit)?;
    if exit.relay_pool.tier_mode != RelayTierMode::Split2Tier {
        return Ok(());
    }

    let tier1_keys: HashSet<(&str, &str)> = expand_sources(
        &exit.relay_pool.tier1_sources,
        &exit.relay_pool.exclude,
        exit.relay_pool.max_per_entry,
        &exit.exit_node,
        pool,
    )
    .into_iter()
    .map(|n| (n.source_id.as_str(), n.fingerprint.as_str()))
    .collect();
    let tier2_keys: HashSet<(&str, &str)> = expand_sources(
        &exit.relay_pool.tier2_sources,
        &exit.relay_pool.exclude,
        exit.relay_pool.max_per_entry,
        &exit.exit_node,
        pool,
    )
    .into_iter()
    .map(|n| (n.source_id.as_str(), n.fingerprint.as_str()))
    .collect();

    for spec in exit
        .manual_route
        .primary
        .iter()
        .chain(exit.manual_route.backups.iter())
        .filter(|spec| spec.hops.len() == 2)
    {
        if let [h1, h2] = spec.hops.as_slice() {
            let h1_in_t2_only = !tier1_keys.contains(&h1.identity_key()) && tier2_keys.contains(&h1.identity_key());
            let h2_in_t1_only = !tier2_keys.contains(&h2.identity_key()) && tier1_keys.contains(&h2.identity_key());
            if h1_in_t2_only || h2_in_t1_only {
                return Err(ChainError::DagValidation {
                    exit_id: exit.id.clone(),
                    reason: "2-hop manual route in split_2tier mode must flow from Tier 1 to Tier 2".to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn validate_manual_path(exit: &ChainExitConfig, spec: &ManualPathSpec, label: &str) -> Result<(), ChainError> {
    if spec.hops.len() > 2 {
        return Err(ChainError::DagValidation {
            exit_id: exit.id.clone(),
            reason: format!("{label} route supports at most 2 relay hops"),
        });
    }
    for hop in &spec.hops {
        if hop.display_name.starts_with(RESERVED_OBJECT_PREFIX) {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: format!(
                    "{label} route references reserved internal proxy '{}'",
                    hop.display_name
                ),
            });
        }
        if hop.identity_key() == exit.exit_node.identity_key() {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: format!("{label} route cannot loop exit node '{}' as a relay", hop.display_name),
            });
        }
    }
    if let [h1, h2] = spec.hops.as_slice() {
        if h1.identity_key() == h2.identity_key() {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: format!("{label} route repeats relay '{}'", h1.display_name),
            });
        }
        if !h1.entry_domain.is_empty() && h1.entry_domain == h2.entry_domain {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: format!(
                    "{label} route chains two relays on the same entry host '{}'",
                    h1.entry_domain
                ),
            });
        }
    }
    Ok(())
}

pub(crate) fn push_unique_path(out: &mut Vec<CompiledPath>, seen: &mut HashSet<String>, path: CompiledPath) -> bool {
    if seen.insert(path.path_id.clone()) {
        out.push(path);
        true
    } else {
        false
    }
}

pub(crate) fn build_compiled_path(exit: &ChainExitConfig, origin: PathOrigin, hops: Vec<NodeRef>) -> CompiledPath {
    let path_id = compute_path_id(&exit.exit_node, &hops);
    let short = &path_id[..8];
    let (obj_name, helper_r2_obj_name) = match (origin, hops.len()) {
        (PathOrigin::Direct, _) | (PathOrigin::ManualPrimary | PathOrigin::ManualBackup, 0) => {
            (format!("{}{}.direct", RESERVED_OBJECT_PREFIX, exit.id), None)
        }
        (PathOrigin::ManualPrimary | PathOrigin::ManualBackup, 1) => {
            (format!("{}{}.u.{short}", RESERVED_OBJECT_PREFIX, exit.id), None)
        }
        (PathOrigin::ManualPrimary | PathOrigin::ManualBackup, _) => (
            format!("{}{}.u.{short}", RESERVED_OBJECT_PREFIX, exit.id),
            Some(format!("{}{}.r2.{short}", RESERVED_OBJECT_PREFIX, exit.id)),
        ),
        (PathOrigin::Auto1Hop, _) => (format!("{}{}.p1.{short}", RESERVED_OBJECT_PREFIX, exit.id), None),
        (PathOrigin::Auto2Hop, _) => (
            format!("{}{}.p2.{short}", RESERVED_OBJECT_PREFIX, exit.id),
            Some(format!("{}{}.r2.{short}", RESERVED_OBJECT_PREFIX, exit.id)),
        ),
    };
    let entry_domain = hops
        .first()
        .map_or_else(|| exit.exit_node.entry_domain.clone(), |h| h.entry_domain.clone());

    CompiledPath {
        path_id,
        exit_id: exit.id.clone(),
        obj_name,
        helper_r2_obj_name,
        origin,
        hops,
        entry_domain,
    }
}

#[must_use]
pub fn compute_path_id(exit_node: &NodeRef, hops: &[NodeRef]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(exit_node.source_id.as_bytes());
    hasher.update(b":");
    hasher.update(exit_node.fingerprint.as_bytes());
    for hop in hops {
        hasher.update(b"|");
        hasher.update(hop.source_id.as_bytes());
        hasher.update(b":");
        hasher.update(hop.fingerprint.as_bytes());
    }
    hex::encode(&hasher.finalize()[..12])
}

fn is_valid_exit_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
