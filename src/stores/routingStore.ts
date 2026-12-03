import { create } from 'zustand'

import {
  type BudgetStatusView,
  type ChainSnapshot,
  type CompileAlert,
  type GlobalBypassWarning,
  type OutboundTarget,
  type ProbeSettings,
  type RoutingConfig,
  type RoutingMode,
  fetchChainSnapshot,
  saveProbeSettings,
  saveRoutingConfig,
  switchDefaultOutbound,
  switchRoutingMode,
} from '@/api/chain'
import {
  type ClashInfo,
  type ProfilesConfig,
  type RunStateView,
  type VergeConfig,
  type VergePatch,
  fetchClashInfo,
  fetchProfiles,
  fetchRuntimeState,
  fetchVergeConfig,
  patchVergeConfig,
} from '@/api/routing'
import { normalizeCommandError } from '@/api/tauri'
import { useTelemetryStore } from '@/stores/telemetryStore'
import { useTopologyStore } from '@/stores/topologyStore'

type LoadState =
  | { status: 'loading' }
  | { status: 'ready' }
  | { status: 'error'; reason: string }

interface RoutingState {
  loadState: LoadState
  actionError: string | null
  routing: RoutingConfig | null
  activeExitIds: string[]
  alerts: CompileAlert[]
  globalBypassWarning: GlobalBypassWarning | null
  probe: ProbeSettings | null
  probePort: number
  budget: BudgetStatusView | null
  verge: VergeConfig | null
  profiles: ProfilesConfig | null
  runtimeState: RunStateView | null
  clashInfo: ClashInfo | null
  applyChainSnapshot: (snapshot: ChainSnapshot) => void
  hydrateAll: () => Promise<void>
  refreshChain: () => Promise<void>
  refreshVerge: () => Promise<void>
  refreshProfiles: () => Promise<void>
  refreshRuntimeState: () => Promise<RunStateView>
  setRuntimeState: (runtimeState: RunStateView) => void
  switchMode: (mode: RoutingMode) => Promise<void>
  switchOutbound: (target: OutboundTarget) => Promise<void>
  saveRouting: (routing: RoutingConfig) => Promise<boolean>
  saveProbe: (probe: ProbeSettings) => Promise<boolean>
  patchVerge: (patch: VergePatch) => Promise<boolean>
  clearActionError: () => void
}

export const useRoutingStore = create<RoutingState>((set, get) => {
  const applyChainSnapshot = (snapshot: ChainSnapshot) => {
    set({
      routing: snapshot.workspace.routing,
      activeExitIds: snapshot.activeExitIds,
      alerts: snapshot.alerts,
      globalBypassWarning: snapshot.globalBypassWarning,
      probe: snapshot.workspace.probe,
      probePort: snapshot.probePort,
      budget: snapshot.budget,
      loadState: { status: 'ready' },
    })
    useTopologyStore.getState().applySnapshot(snapshot)
  }

  useTopologyStore.getState().registerSnapshotHook((snapshot) => {
    set({
      routing: snapshot.workspace.routing,
      activeExitIds: snapshot.activeExitIds,
      alerts: snapshot.alerts,
      globalBypassWarning: snapshot.globalBypassWarning,
      probe: snapshot.workspace.probe,
      probePort: snapshot.probePort,
      budget: snapshot.budget,
    })
  })

  return {
    loadState: { status: 'loading' },
    actionError: null,
    routing: null,
    activeExitIds: [],
    alerts: [],
    globalBypassWarning: null,
    probe: null,
    probePort: 17899,
    budget: null,
    verge: null,
    profiles: null,
    runtimeState: null,
    clashInfo: null,

    applyChainSnapshot,

    clearActionError: () => set({ actionError: null }),

    hydrateAll: async () => {
      set({ loadState: { status: 'loading' }, actionError: null })
      try {
        const [snapshot, verge, profiles, runtimeState, clashInfo] =
          await Promise.all([
            fetchChainSnapshot(),
            fetchVergeConfig(),
            fetchProfiles(),
            fetchRuntimeState(),
            fetchClashInfo(),
          ])
        applyChainSnapshot(snapshot)
        set({ verge, profiles, runtimeState, clashInfo })
        void useTelemetryStore.getState().hydrateNodeDelays()
      } catch (error) {
        set({
          loadState: { status: 'error', reason: normalizeCommandError(error) },
        })
      }
    },

    refreshChain: async () => {
      try {
        const snapshot = await fetchChainSnapshot()
        applyChainSnapshot(snapshot)
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
      }
    },

    refreshVerge: async () => {
      try {
        const [verge, runtimeState, clashInfo] = await Promise.all([
          fetchVergeConfig(),
          fetchRuntimeState(),
          fetchClashInfo(),
        ])
        set({ verge, runtimeState, clashInfo })
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
      }
    },

    refreshProfiles: async () => {
      try {
        const profiles = await fetchProfiles()
        const snapshot = await fetchChainSnapshot()
        set({ profiles })
        applyChainSnapshot(snapshot)
        void useTelemetryStore.getState().hydrateNodeDelays()
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
      }
    },

    refreshRuntimeState: async () => {
      const runtimeState = await fetchRuntimeState()
      set({ runtimeState })
      return runtimeState
    },

    setRuntimeState: (runtimeState) => set({ runtimeState }),

    switchMode: async (mode) => {
      set({ actionError: null })
      try {
        const snapshot = await switchRoutingMode(mode)
        applyChainSnapshot(snapshot)
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
      }
    },

    switchOutbound: async (target) => {
      set({ actionError: null })
      try {
        const snapshot = await switchDefaultOutbound(target)
        applyChainSnapshot(snapshot)
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
      }
    },

    saveRouting: async (routing) => {
      set({ actionError: null })
      try {
        const snapshot = await saveRoutingConfig(routing)
        applyChainSnapshot(snapshot)
        return true
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
        return false
      }
    },

    saveProbe: async (probe) => {
      set({ actionError: null })
      try {
        const snapshot = await saveProbeSettings(probe)
        applyChainSnapshot(snapshot)
        return true
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
        return false
      }
    },

    patchVerge: async (patch) => {
      set({ actionError: null })
      try {
        await patchVergeConfig(patch)
        await get().refreshVerge()
        return true
      } catch (error) {
        set({ actionError: normalizeCommandError(error) })
        return false
      }
    },
  }
})
