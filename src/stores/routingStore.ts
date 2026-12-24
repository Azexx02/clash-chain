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
  type DeepLinkImportEvent,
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
  vergePatching: boolean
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
  deepLinkImport: DeepLinkImportEvent | null
  applyChainSnapshot: (snapshot: ChainSnapshot) => void
  hydrateAll: () => Promise<void>
  refreshChain: () => Promise<void>
  refreshVerge: () => Promise<void>
  refreshProfiles: () => Promise<void>
  refreshRuntimeState: () => Promise<RunStateView>
  setRuntimeState: (runtimeState: RunStateView) => void
  receiveDeepLinkImport: (event: DeepLinkImportEvent) => boolean
  clearDeepLinkImport: () => void
  switchMode: (mode: RoutingMode) => Promise<void>
  switchOutbound: (target: OutboundTarget) => Promise<void>
  saveRouting: (routing: RoutingConfig) => Promise<boolean>
  saveProbe: (probe: ProbeSettings) => Promise<boolean>
  patchVerge: (patch: VergePatch) => Promise<boolean>
  clearActionError: () => void
}

export const useRoutingStore = create<RoutingState>((set, get) => {
  let runtimeStateSeq = 0
  let lastDeepLinkId = 0
  let lastDeepLinkStatus: DeepLinkImportEvent['status'] | null = null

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
    vergePatching: false,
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
    deepLinkImport: null,

    applyChainSnapshot,

    clearActionError: () => set({ actionError: null }),

    receiveDeepLinkImport: (event) => {
      if (
        event.id < lastDeepLinkId ||
        (event.id === lastDeepLinkId && event.status === lastDeepLinkStatus)
      ) {
        return false
      }
      lastDeepLinkId = event.id
      lastDeepLinkStatus = event.status
      set({ deepLinkImport: event })
      return true
    },

    clearDeepLinkImport: () => set({ deepLinkImport: null }),

    hydrateAll: async () => {
      const seq = ++runtimeStateSeq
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
        set((state) => ({
          verge,
          profiles,
          clashInfo,
          runtimeState:
            seq === runtimeStateSeq ? runtimeState : state.runtimeState,
        }))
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
      const seq = ++runtimeStateSeq
      try {
        const [verge, runtimeState, clashInfo] = await Promise.all([
          fetchVergeConfig(),
          fetchRuntimeState(),
          fetchClashInfo(),
        ])
        set((state) => ({
          verge,
          clashInfo,
          runtimeState:
            seq === runtimeStateSeq ? runtimeState : state.runtimeState,
        }))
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
      const seq = ++runtimeStateSeq
      const runtimeState = await fetchRuntimeState()
      if (seq === runtimeStateSeq) {
        set({ runtimeState })
        return runtimeState
      }
      return get().runtimeState ?? runtimeState
    },

    setRuntimeState: (runtimeState) => {
      runtimeStateSeq += 1
      set({ runtimeState })
    },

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
      if (get().vergePatching) {
        return false
      }
      set({ actionError: null, vergePatching: true })
      try {
        await patchVergeConfig(patch)
        await get().refreshVerge()
        return true
      } catch (error) {
        const message = normalizeCommandError(error)
        await get()
          .refreshVerge()
          .catch(() => null)
        set({ actionError: message })
        return false
      } finally {
        set({ vergePatching: false })
      }
    },
  }
})
