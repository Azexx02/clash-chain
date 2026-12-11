use crate::compiler::CompiledExitInfo;
use crate::dag::CompiledPath;
use crate::gateway::{Clock, MihomoGateway};
use crate::guard::ExitGuardEngine;
use crate::history::{HistoryStore, TimeSlot, compute_env_fingerprint};

impl<G: MihomoGateway + 'static, C: Clock + 'static> ExitGuardEngine<G, C> {
    pub async fn load_history_store(&self, store: HistoryStore) {
        *self.history.write().await = store;
    }

    pub async fn export_history_store(&self) -> HistoryStore {
        self.history.read().await.clone()
    }

    pub async fn set_network_id(&self, network_id: String) {
        {
            let mut guard = self.network_id.write().await;
            if *guard == network_id {
                return;
            }
            *guard = network_id;
        }
        let handles: Vec<_> = self.exits.read().await.values().cloned().collect();
        let active = self.active_exit_ids.read().await.clone();
        for lock in handles {
            let mut state = lock.lock().await;
            if active.contains(&state.info.exit_id) && state.info.healthy && !state.info.paused {
                state.ranker.next_rank_ts = 0;
            }
        }
        self.bump_revision();
    }

    pub(crate) async fn current_slot_env(&self, exit_fingerprint: &str) -> (TimeSlot, String) {
        let net_id = self.network_id.read().await.clone();
        let env_fp = compute_env_fingerprint(&net_id, exit_fingerprint);
        let slot = self.history.read().await.resolve_slot_for_network(
            &net_id,
            &env_fp,
            self.clock.now_unix_secs(),
            self.clock.local_hour(),
            self.clock.utc_offset_secs(),
        );
        (slot, env_fp)
    }

    pub(crate) async fn pick_cold_start_path_idx(&self, info: &CompiledExitInfo) -> usize {
        let (candidate_ids, default_idx) = crate::state_sync::collect_cold_start_candidate_ids(info);
        let (slot, env_fp) = self.current_slot_env(&info.exit_fingerprint).await;
        let now = self.clock.now_unix_secs();
        let best_id = self
            .history
            .read()
            .await
            .best_prior_path(&env_fp, slot, &candidate_ids, now);
        best_id
            .and_then(|id| info.paths.iter().position(|p| p.path_id == id))
            .unwrap_or(default_idx)
    }

    pub(crate) async fn sort_paths_by_prior(&self, paths: &mut [CompiledPath], exit_fingerprint: &str, now: u64) {
        let (slot, env_fp) = self.current_slot_env(exit_fingerprint).await;
        let hist = self.history.read().await;
        paths.sort_by(|a, b| {
            let sa = hist.score_for(&env_fp, slot, &a.path_id, now).unwrap_or(0.0);
            let sb = hist.score_for(&env_fp, slot, &b.path_id, now).unwrap_or(0.0);
            sb.total_cmp(&sa)
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn record_l3_sample(
        &self,
        exit_fingerprint: &str,
        path_id: &str,
        ok: bool,
        throughput_kbps: u32,
        ttfb_ms: u32,
        observed_ip: Option<&str>,
        now: u64,
    ) {
        let net_id = self.network_id.read().await.clone();
        let env_fp = compute_env_fingerprint(&net_id, exit_fingerprint);
        let offset = self.clock.utc_offset_secs();
        let mut hist = self.history.write().await;
        let anchored = hist.anchor_network_offset(&net_id, offset);
        let slot = hist.resolve_slot_for_network(
            &net_id,
            &env_fp,
            self.clock.now_unix_secs(),
            self.clock.local_hour(),
            offset,
        );
        hist.record_sample_with_offset(
            &env_fp,
            slot,
            Some(anchored),
            path_id,
            ok,
            throughput_kbps,
            ttfb_ms,
            observed_ip,
            now,
        );
    }
}
