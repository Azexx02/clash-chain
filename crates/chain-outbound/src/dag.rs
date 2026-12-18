use crate::asset::AssetPool;
use crate::error::ChainError;
use crate::fingerprint::RESERVED_OBJECT_PREFIX;
use crate::graph_validate::validate_graph_edges;
use crate::model::{ChainExitConfig, ManualPathMode, ManualPathSpec, NodeRef, RelayTierMode};
use crate::prune::expand_sources;
use crate::telemetry::PathOrigin;
use sha2::{Digest as _, Sha256};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledPath {
    pub path_id: String,
    pub exit_id: String,
    pub obj_name: String,
    pub helper_obj_names: Vec<String>,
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
    validate_graph_edges(exit, pool)?;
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

    for spec in exit.manual_route.primary.iter().chain(exit.manual_route.backups.iter()) {
        match (spec.mode, spec.hops.as_slice()) {
            (ManualPathMode::FixedEntry, [h1]) => {
                if !tier1_keys.contains(&h1.identity_key()) && tier2_keys.contains(&h1.identity_key()) {
                    return Err(ChainError::DagValidation {
                        exit_id: exit.id.clone(),
                        reason: "fixed-entry route in split_2tier mode must start from Tier 1".to_owned(),
                    });
                }
            }
            (ManualPathMode::Exact | ManualPathMode::FixedEnds | ManualPathMode::FixedSegment, [h1, h2]) => {
                let h1_in_t2_only = !tier1_keys.contains(&h1.identity_key()) && tier2_keys.contains(&h1.identity_key());
                let h2_in_t1_only = !tier2_keys.contains(&h2.identity_key()) && tier1_keys.contains(&h2.identity_key());
                if h1_in_t2_only || h2_in_t1_only {
                    return Err(ChainError::DagValidation {
                        exit_id: exit.id.clone(),
                        reason: "2-hop manual route in split_2tier mode must flow from Tier 1 to Tier 2".to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_manual_path(exit: &ChainExitConfig, spec: &ManualPathSpec, label: &str) -> Result<(), ChainError> {
    let max_hops = usize::from(exit.relay_pool.max_hops.max(1));
    match spec.mode {
        ManualPathMode::Exact => {
            if spec.hops.len() > max_hops {
                return Err(ChainError::DagValidation {
                    exit_id: exit.id.clone(),
                    reason: format!("{label} route supports at most {max_hops} relay hops"),
                });
            }
        }
        ManualPathMode::FixedEntry => {
            if spec.hops.len() != 1 {
                return Err(ChainError::DagValidation {
                    exit_id: exit.id.clone(),
                    reason: format!("{label} fixed-entry route requires exactly 1 entry relay"),
                });
            }
        }
        ManualPathMode::FixedExit => {
            if spec.hops.len() != 1 {
                return Err(ChainError::DagValidation {
                    exit_id: exit.id.clone(),
                    reason: format!("{label} fixed-exit route requires exactly 1 exit-bridge relay"),
                });
            }
        }
        ManualPathMode::FixedEnds | ManualPathMode::FixedSegment => {
            if max_hops < 2 {
                return Err(ChainError::DagValidation {
                    exit_id: exit.id.clone(),
                    reason: format!("{label} 2-hop constraint route requires max_hops >= 2"),
                });
            }
            if spec.hops.len() != 2 {
                return Err(ChainError::DagValidation {
                    exit_id: exit.id.clone(),
                    reason: format!("{label} 2-hop constraint route requires exactly 2 relays"),
                });
            }
        }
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
        if hop.identity_key() == exit.exit_node.identity_key() || hop.fingerprint == exit.exit_node.fingerprint {
            return Err(ChainError::DagValidation {
                exit_id: exit.id.clone(),
                reason: format!("{label} route cannot loop exit node '{}' as a relay", hop.display_name),
            });
        }
    }
    for (idx, h1) in spec.hops.iter().enumerate() {
        for h2 in &spec.hops[idx + 1..] {
            if h1.identity_key() == h2.identity_key() || h1.fingerprint == h2.fingerprint {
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
    }
    Ok(())
}

fn path_has_duplicate_hop(path: &CompiledPath) -> bool {
    for (i, a) in path.hops.iter().enumerate() {
        for b in &path.hops[i + 1..] {
            if a.fingerprint == b.fingerprint
                || (a.source_id == b.source_id && a.display_name == b.display_name)
                || (!a.entry_domain.is_empty() && a.entry_domain == b.entry_domain)
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn push_unique_path(out: &mut Vec<CompiledPath>, seen: &mut HashSet<String>, path: CompiledPath) -> bool {
    if path_has_duplicate_hop(&path) {
        return false;
    }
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
    let (obj_name, helper_obj_names) = match (origin, hops.len()) {
        (PathOrigin::Direct, _) | (PathOrigin::ManualPrimary | PathOrigin::ManualBackup, 0) => {
            (format!("{}{}.direct", RESERVED_OBJECT_PREFIX, exit.id), Vec::new())
        }
        (PathOrigin::ManualPrimary | PathOrigin::ManualBackup, 1) => {
            (format!("{}{}.u.{short}", RESERVED_OBJECT_PREFIX, exit.id), Vec::new())
        }
        (PathOrigin::ManualPrimary | PathOrigin::ManualBackup, n) => (
            format!("{}{}.u.{short}", RESERVED_OBJECT_PREFIX, exit.id),
            (2..=n)
                .map(|idx| format!("{}{}.r{idx}.{short}", RESERVED_OBJECT_PREFIX, exit.id))
                .collect(),
        ),
        (PathOrigin::Auto1Hop, _) => (format!("{}{}.p1.{short}", RESERVED_OBJECT_PREFIX, exit.id), Vec::new()),
        (PathOrigin::Auto2Hop, n) => {
            let hops_n = n.max(2);
            (
                format!("{}{}.p{hops_n}.{short}", RESERVED_OBJECT_PREFIX, exit.id),
                (2..=hops_n)
                    .map(|idx| format!("{}{}.r{idx}.{short}", RESERVED_OBJECT_PREFIX, exit.id))
                    .collect(),
            )
        }
    };
    let entry_domain = hops
        .first()
        .map_or_else(|| exit.exit_node.entry_domain.clone(), |h| h.entry_domain.clone());

    CompiledPath {
        path_id,
        exit_id: exit.id.clone(),
        obj_name,
        helper_obj_names,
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
