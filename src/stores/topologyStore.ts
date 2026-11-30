import { create } from 'zustand'

import {
  type ChainExit,
  type ChainSnapshot,
  type ExitIpCheckResult,
  type SubscriptionSummary,
  deleteChainExit,
  toggleChainExitPause,
  upsertChainExit,
  verifyChainExitIp,
} from '@/api/chain'
import { normalizeCommandError } from '@/api/tauri'
import { useTelemetryStore } from '@/stores/telemetryStore'

export type MutationState =
  | { status: 'idle' }
  | { status: 'saving' }
  | { status: 'error'; reason: string }

interface TopologyState {
  subscriptions: SubscriptionSummary[]
  chainExits: ChainExit[]
  selectedExitId: string | null
  mutation: MutationState
  onSnapshotCommitted: ((snapshot: ChainSnapshot) => void) | null
  registerSnapshotHook: (fn: (snapshot: ChainSnapshot) => void) => void
  applySnapshot: (snapshot: ChainSnapshot) => void
  selectExit: (exitId: string | null) => void
  upsertExit: (exit: ChainExit) => Promise<boolean>
  deleteExit: (exitId: string) => Promise<boolean>
  togglePause: (exitId: string, paused: boolean) => Promise<boolean>
  verifyExitIp: (exitId: string) => Promise<ExitIpCheckResult | null>
  clearMutationError: () => void
}

export const useTopologyStore = create<TopologyState>((set, get) => ({
  subscriptions: [],
  chainExits: [],
  selectedExitId: null,
  mutation: { status: 'idle' },
  onSnapshotCommitted: null,

  registerSnapshotHook: (fn) => set({ onSnapshotCommitted: fn }),

  applySnapshot: (snapshot) => {
    const exits = snapshot.workspace.chainExits
    const currentSelected = get().selectedExitId
    const stillExists =
      currentSelected !== null && exits.some((e) => e.id === currentSelected)
    const nextSelected = stillExists ? currentSelected : (exits[0]?.id ?? null)

    set({
      subscriptions: snapshot.subscriptions,
      chainExits: exits,
      selectedExitId: nextSelected,
    })
    useTelemetryStore.getState().replaceTelemetry(snapshot.telemetry)
  },

  selectExit: (exitId) => set({ selectedExitId: exitId }),

  clearMutationError: () => set({ mutation: { status: 'idle' } }),

  upsertExit: async (exit) => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await upsertChainExit(exit)
      set({ mutation: { status: 'idle' }, selectedExitId: exit.id })
      get().applySnapshot(snap)
      get().onSnapshotCommitted?.(snap)
      return true
    } catch (error) {
      set({
        mutation: { status: 'error', reason: normalizeCommandError(error) },
      })
      return false
    }
  },

  deleteExit: async (exitId) => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await deleteChainExit(exitId)
      set({ mutation: { status: 'idle' } })
      get().applySnapshot(snap)
      get().onSnapshotCommitted?.(snap)
      return true
    } catch (error) {
      set({
        mutation: { status: 'error', reason: normalizeCommandError(error) },
      })
      return false
    }
  },

  togglePause: async (exitId, paused) => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await toggleChainExitPause(exitId, paused)
      set({ mutation: { status: 'idle' } })
      get().applySnapshot(snap)
      get().onSnapshotCommitted?.(snap)
      return true
    } catch (error) {
      set({
        mutation: { status: 'error', reason: normalizeCommandError(error) },
      })
      return false
    }
  },

  verifyExitIp: async (exitId) => {
    set({ mutation: { status: 'saving' } })
    try {
      const result = await verifyChainExitIp(exitId)
      set({ mutation: { status: 'idle' } })
      return result
    } catch (error) {
      set({
        mutation: { status: 'error', reason: normalizeCommandError(error) },
      })
      return null
    }
  },
}))
