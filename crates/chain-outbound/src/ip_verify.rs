use crate::error::ChainError;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::supervisor::{apply_active_path_meta, is_manual_degraded, running_state};
use crate::telemetry::{ExitIpCheckResult, ExitRuntimeState, FreezeReason};

const IP_VERIFY_CACHE_TTL_SECS: u64 = 1_800;
const RECENT_RTT_CACHE_TTL_SECS: u64 = 120;

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub(crate) async fn cache_verified_ip(&self, exit_id: &str, path_obj: &str, ip: &str) {
        let now = self.clock.now_unix_secs();
        self.verified_ip_cache
            .write()
            .await
            .insert((exit_id.to_owned(), path_obj.to_owned()), (ip.to_owned(), now));
    }

    pub(crate) async fn cached_verified_ip(&self, exit_id: &str, path_obj: &str) -> Option<String> {
        let now = self.clock.now_unix_secs();
        let entry = self
            .verified_ip_cache
            .read()
            .await
            .get(&(exit_id.to_owned(), path_obj.to_owned()))
            .cloned()?;
        (now.saturating_sub(entry.1) <= IP_VERIFY_CACHE_TTL_SECS).then_some(entry.0)
    }

    pub(crate) async fn invalidate_exit_ip_cache(&self, exit_id: &str) {
        self.verified_ip_cache
            .write()
            .await
            .retain(|(eid, _), _| eid != exit_id);
    }

    pub(crate) async fn cache_recent_rtt(&self, exit_id: &str, path_obj: &str, rtt_ms: u32) {
        let now = self.clock.now_unix_secs();
        self.recent_rtt_cache
            .write()
            .await
            .insert((exit_id.to_owned(), path_obj.to_owned()), (rtt_ms, now));
    }

    pub(crate) async fn cached_recent_rtt(&self, exit_id: &str, path_obj: &str) -> Option<u32> {
        let now = self.clock.now_unix_secs();
        let entry = self
            .recent_rtt_cache
            .read()
            .await
            .get(&(exit_id.to_owned(), path_obj.to_owned()))
            .copied()?;
        (now.saturating_sub(entry.1) <= RECENT_RTT_CACHE_TTL_SECS).then_some(entry.0)
    }

    pub async fn verify_exit_ip(&self, exit_id: &str) -> Result<ExitIpCheckResult, ChainError> {
        let lock = self
            .exits
            .read()
            .await
            .get(exit_id)
            .cloned()
            .ok_or_else(|| ChainError::ExitNotFound {
                exit_id: exit_id.to_owned(),
            })?;
        let path_obj = {
            let guard = lock.lock().await;
            if guard.info.paused {
                return Err(ChainError::IpProbe {
                    detail: format!(
                        "固定出口 '{}' 已暂停，请先取消暂停后再校验出口 IP",
                        guard.info.display_name
                    ),
                });
            }
            guard
                .active_path()
                .map(|p| p.obj_name.clone())
                .ok_or_else(|| ChainError::IpProbe {
                    detail: format!(
                        "固定出口 '{}' 暂无可用路径，请先添加中继或启用直连落地",
                        guard.info.display_name
                    ),
                })?
        };
        let ip_echo_url = self.probe.read().await.ip_echo_url.clone();
        let observed_ip = self.gateway.fetch_exit_ip(&path_obj, &ip_echo_url).await?;
        self.cache_verified_ip(exit_id, &path_obj, &observed_ip).await;

        let mut baselines = self.baselines.write().await;
        let baseline = baselines
            .entry(exit_id.to_owned())
            .or_insert_with(|| observed_ip.clone())
            .clone();
        drop(baselines);

        let matches_baseline = observed_ip == baseline;
        if !matches_baseline {
            self.invalidate_exit_ip_cache(exit_id).await;
        }
        let mut guard = lock.lock().await;
        guard.telemetry.baseline_exit_ip = Some(baseline.clone());
        guard.telemetry.observed_exit_ip = Some(observed_ip.clone());
        if !matches_baseline {
            guard.telemetry.state = ExitRuntimeState::Frozen {
                reason: FreezeReason::IpDrift {
                    baseline_ip: baseline.clone(),
                    observed_ip: observed_ip.clone(),
                },
            };
            guard.telemetry.message = Some("Detected exit IP drift; optimization frozen".to_owned());
        }
        drop(guard);
        self.bump_revision();
        Ok(ExitIpCheckResult {
            exit_id: exit_id.to_owned(),
            path_obj,
            observed_ip,
            baseline_ip: Some(baseline),
            matches_baseline,
        })
    }

    pub async fn apply_path_override(&self, exit_id: &str, path_obj: &str) -> Result<(), ChainError> {
        let lock = self
            .exits
            .read()
            .await
            .get(exit_id)
            .cloned()
            .ok_or_else(|| ChainError::ExitNotFound {
                exit_id: exit_id.to_owned(),
            })?;
        let cached_ip = self.cached_verified_ip(exit_id, path_obj).await;
        let cached_rtt = self.cached_recent_rtt(exit_id, path_obj).await;

        let (idx, path, selector_group, baseline_ip) = {
            let state = lock.lock().await;
            if state.info.paused {
                return Err(ChainError::DagValidation {
                    exit_id: exit_id.to_owned(),
                    reason: format!(
                        "固定出口 '{}' 已暂停，请先取消暂停后再切换路径",
                        state.info.display_name
                    ),
                });
            }
            let Some((idx, path)) = state
                .info
                .paths
                .iter()
                .enumerate()
                .find(|(_, p)| p.obj_name == path_obj)
                .map(|(i, p)| (i, p.clone()))
            else {
                return Err(ChainError::DagValidation {
                    exit_id: exit_id.to_owned(),
                    reason: format!("path '{path_obj}' does not belong to exit '{exit_id}'"),
                });
            };
            (
                idx,
                path,
                state.info.selector_group.clone(),
                state.telemetry.baseline_exit_ip.clone(),
            )
        };

        let probe = self.probe.read().await.clone();
        let target_url = probe
            .targets
            .first()
            .map_or("https://cp.cloudflare.com/generate_204", String::as_str);
        let rtt = if let Some(hit) = cached_rtt {
            hit
        } else {
            let Ok(measured) = self.gateway.delay_proxy(path_obj, target_url, 5_000).await else {
                return Err(ChainError::MihomoGateway {
                    operation: "pre_switch_probe".to_owned(),
                    detail: format!("目标路径 '{path_obj}' 实时探测不可达，已保持当前路线"),
                });
            };
            self.cache_recent_rtt(exit_id, path_obj, measured).await;
            measured
        };

        if let Some(baseline) = baseline_ip {
            let observed = if let Some(ip) = cached_ip {
                ip
            } else {
                let fetched = self.gateway.fetch_exit_ip(path_obj, &probe.ip_echo_url).await?;
                self.cache_verified_ip(exit_id, path_obj, &fetched).await;
                fetched
            };
            if observed != baseline {
                self.invalidate_exit_ip_cache(exit_id).await;
                let mut state = lock.lock().await;
                state.telemetry.observed_exit_ip = Some(observed.clone());
                state.telemetry.state = ExitRuntimeState::Frozen {
                    reason: FreezeReason::IpDrift {
                        baseline_ip: baseline,
                        observed_ip: observed,
                    },
                };
                state.telemetry.message = Some("Detected exit IP drift before applying path; frozen".to_owned());
                drop(state);
                self.bump_revision();
                return Ok(());
            }
            lock.lock().await.telemetry.observed_exit_ip = Some(observed);
        }

        self.gateway.select_group_proxy(&selector_group, path_obj).await?;

        let mut state = lock.lock().await;
        if state.info.paths.get(idx).is_some_and(|p| p.path_id == path.path_id) {
            state.active_path_idx = idx;
            state.telemetry.consecutive_failures = 0;
            state.telemetry.last_rtt_ms = Some(rtt);
            apply_active_path_meta(&mut state.telemetry, &path);
            state.telemetry.state = running_state(&path, is_manual_degraded(&state.info.paths, &path));
            state.telemetry.message = None;
        }
        drop(state);
        self.bump_revision();
        Ok(())
    }
}
