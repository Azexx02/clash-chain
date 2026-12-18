use super::CmdResult;
use crate::core::chain_runtime::{ChainRuntimeService, ChainSnapshotView};
use crate::core::handle::Handle;
use chain_outbound::{Layer2Engine, SubscriptionRulesPreview, rule_set_provider_name, source_group_target_name};
use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RuleSetRuntimeStatus {
    pub rule_count: u32,
    pub updated_at: String,
}

#[tauri::command]
#[specta::specta]
pub async fn set_workbench_inspected_exit(exit_id: Option<String>) -> CmdResult<()> {
    ChainRuntimeService::global().set_inspected_exit(exit_id).await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn preview_subscription_extracted_rules(
    source_id: String,
    limit: Option<u32>,
) -> CmdResult<SubscriptionRulesPreview> {
    ChainRuntimeService::global()
        .preview_subscription_rules(&source_id, limit)
        .await
        .map_err(Into::into)
}

#[tauri::command]
#[specta::specta]
pub async fn get_rule_set_statuses() -> CmdResult<HashMap<String, RuleSetRuntimeStatus>> {
    let Ok(snap) = ChainRuntimeService::global().snapshot().await else {
        return Ok(HashMap::new());
    };
    let Layer2Engine::Builtin { rule_sets, .. } = &snap.workspace.routing.layer2_engine;
    let Ok(providers) = Handle::mihomo().get_rule_providers().await else {
        return Ok(HashMap::new());
    };
    let mut out = HashMap::new();
    for rs in rule_sets {
        let p_name = rule_set_provider_name(&rs.id);
        if let Some(provider) = providers.providers.get(&p_name) {
            out.insert(
                rs.id.clone(),
                RuleSetRuntimeStatus {
                    rule_count: provider.rule_count,
                    updated_at: provider.updated_at.clone(),
                },
            );
        }
    }
    Ok(out)
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_rule_set(ruleset_id: String) -> CmdResult<Option<RuleSetRuntimeStatus>> {
    let p_name = rule_set_provider_name(&ruleset_id);
    Handle::mihomo()
        .update_rule_provider(&p_name)
        .await
        .map_err(|e| super::coded_error("RULESET_REFRESH_FAILED", format!("{e:#}")))?;
    let Ok(providers) = Handle::mihomo().get_rule_providers().await else {
        return Ok(None);
    };
    Ok(providers.providers.get(&p_name).map(|p| RuleSetRuntimeStatus {
        rule_count: p.rule_count,
        updated_at: p.updated_at.clone(),
    }))
}

pub(super) fn build_audit_label_maps(
    snapshot: &ChainSnapshotView,
) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut group_labels: HashMap<String, String> = snapshot
        .workspace
        .custom_groups
        .iter()
        .map(|g| (format!("_co.cg.{}", g.id), format!("⚙ {}", g.name)))
        .collect();
    for sub in &snapshot.subscriptions {
        for grp in &sub.groups {
            let target = source_group_target_name(&sub.source_id, &grp.group_name);
            group_labels.insert(target, format!("📦 {} / {}", sub.label, grp.group_name));
        }
    }
    let Layer2Engine::Builtin { rule_sets, .. } = &snapshot.workspace.routing.layer2_engine;
    let ruleset_names = rule_sets
        .iter()
        .map(|rs| (rule_set_provider_name(&rs.id), rs.name.clone()))
        .collect();
    (group_labels, ruleset_names)
}
