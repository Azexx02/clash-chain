use crate::config::{Config, IVerge};
use crate::core::{CoreManager, manager::RunningMode, runstate::RUN_STATE, tray::Tray};
use anyhow::Result;
use clash_verge_draft::SharedDraft;
use clash_verge_logging::{Type, logging, logging_error};
use serde_yaml_ng::Mapping;
use tokio::sync::MutexGuard;

pub async fn patch_clash(patch: &Mapping) -> Result<()> {
    let config_write = Config::try_lock_config_write()?;
    super::executor::apply(
        &config_write,
        super::executor::Patch::Clash(patch),
        super::effects::clash_effects(patch),
    )
    .await
}

/// Apply a patch, then reconcile TUN when its setting changes.
///
/// TUN patches do not always produce a Run State transition, so reconciliation is explicit.
pub async fn patch_verge(patch: &IVerge, not_save_file: bool) -> Result<()> {
    if let Some(enable_tun) = patch.enable_tun_mode {
        let state = RUN_STATE.state();
        logging!(
            info,
            Type::Core,
            "patch_verge requested enable_tun_mode={enable_tun} (mode={:?}, service={:?}, tun_capable={})",
            state.mode,
            state.health,
            state.tun_capable()
        );
        if enable_tun && !state.is_admin && state.service_usable() && !matches!(state.mode, RunningMode::Service) {
            logging!(
                info,
                Type::Core,
                "Service is ready while core is not in Service mode; restarting core into Service mode before enabling TUN"
            );
            Box::pin(CoreManager::global().restart_core()).await?;
            logging_error!(Type::Tray, Box::pin(Tray::global().update_part()).await);
        }
    }
    apply_verge_patch(patch, not_save_file).await?;
    if patch.enable_tun_mode.is_some() {
        super::reconcile_tun_availability().await;
    }
    Ok(())
}

/// Apply a patch without post-update reconciliation.
pub(super) async fn apply_verge_patch(patch: &IVerge, not_save_file: bool) -> Result<()> {
    let config_write = Config::lock_config_write().await;
    apply_verge_patch_locked(&config_write, patch, not_save_file).await
}

/// Apply a patch with the shared configuration write lock already held.
/// Callers must pass the guard returned by [`Config::lock_config_write`].
pub(super) async fn apply_verge_patch_locked(
    _config_write: &MutexGuard<'_, ()>,
    patch: &IVerge,
    not_save_file: bool,
) -> Result<()> {
    super::executor::apply(
        _config_write,
        super::executor::Patch::Verge {
            patch,
            persist: !not_save_file,
        },
        super::effects::verge_effects(patch),
    )
    .await
}

pub async fn fetch_verge_config() -> Result<SharedDraft<IVerge>> {
    let draft = Config::verge().await;
    let data = draft.data_arc();
    Ok(data)
}
