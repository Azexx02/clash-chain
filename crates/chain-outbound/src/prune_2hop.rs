use crate::asset::{AssetPool, PhysicalNode};
use crate::dag::{CompiledPath, build_compiled_path, push_unique_path};
use crate::model::ChainExitConfig;
use crate::pool_expand::{nodes_conflict_for_chain, same_single_package_only};
use crate::telemetry::PathOrigin;
use std::collections::{HashMap, HashSet};

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_pruned_2hop(
    exit: &ChainExitConfig,
    pool: &AssetPool,
    s1: &[&PhysicalNode],
    s2: &[&PhysicalNode],
    coupled_next: &HashMap<(String, String), HashSet<(String, String)>>,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<CompiledPath>,
) {
    let mut emitted = 0usize;
    for r1 in s1 {
        let r1_key = (r1.source_id.clone(), r1.fingerprint.clone());
        let required_next = coupled_next.get(&r1_key);
        for r2 in s2 {
            if emitted >= limit {
                return;
            }
            let conflict = nodes_conflict_for_chain(
                &r1.source_id,
                &r1.fingerprint,
                &r1.raw_name,
                &r1.entry_domain,
                &r2.source_id,
                &r2.fingerprint,
                &r2.raw_name,
                &r2.entry_domain,
            );
            let same_pkg = same_single_package_only(
                &r1.source_id,
                &r1.fingerprint,
                &r2.source_id,
                &r2.fingerprint,
                exit,
                pool,
            );
            if conflict || same_pkg {
                continue;
            }
            if let Some(allowed) = required_next
                && !allowed.contains(&(r2.source_id.clone(), r2.fingerprint.clone()))
            {
                continue;
            }
            let path = build_compiled_path(exit, PathOrigin::Auto2Hop, vec![r1.to_node_ref(), r2.to_node_ref()]);
            if push_unique_path(out, seen, path) {
                emitted += 1;
            }
        }
    }
}
