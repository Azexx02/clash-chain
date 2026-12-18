import { create } from 'zustand'

import {
  type ChainExit,
  type ChainSnapshot,
  type CustomProxyGroup,
  type ExitIpCheckResult,
  type RelayPoolConfig,
  type SubscriptionSummary,
  type WorkbenchBoard,
  deleteChainExit,
  saveCustomProxyGroups,
  saveWorkbenchBoards,
  setExcludedRelayNodes,
  setSubscriptionExcludedNodes,
  toggleChainExitPause,
  upsertChainExit,
  verifyChainExitIp,
} from '@/api/chain'
import { normalizeCommandError } from '@/api/tauri'
import { getT } from '@/locales/messages'
import { useTelemetryStore } from '@/stores/telemetryStore'

export type IpVerifyOutcome =
  | { ok: true; result: ExitIpCheckResult }
  | { ok: false; error: string }

type MutationState =
  | { status: 'idle' }
  | { status: 'saving' }
  | { status: 'error'; reason: string }

export function createDefaultRelayPool(): RelayPoolConfig {
  return {
    tierMode: 'unified',
    tier1Sources: [],
    tier2Sources: [],
    exclude: [],
    maxPerEntry: 2,
    maxHops: 2,
    autoMaxHops: 2,
  }
}

function collectFallbackSharedEdges(
  boardExits: ChainExit[],
): WorkbenchBoard['sharedEdges'] {
  const seen = new Set<string>()
  const shared: WorkbenchBoard['sharedEdges'] = []
  for (const exit of boardExits) {
    for (const edge of exit.manualRoute.edges) {
      if (edge.to.kind === 'exit') continue
      const key = `${JSON.stringify(edge.from)}->${JSON.stringify(edge.to)}`
      if (seen.has(key)) continue
      seen.add(key)
      shared.push(edge)
    }
  }
  return shared
}

function normalizeBoards(
  rawBoards: WorkbenchBoard[],
  exits: ChainExit[],
): WorkbenchBoard[] {
  const t = getT()
  if (rawBoards.length > 0) {
    return rawBoards.map((board, idx) => {
      if (board.sharedEdges.length > 0) return board
      const matchingExits = exits.filter(
        (e) =>
          e.boardId === board.id ||
          (idx === 0 && !rawBoards.some((rb) => rb.id === e.boardId)),
      )
      return {
        ...board,
        sharedEdges: collectFallbackSharedEdges(matchingExits),
      }
    })
  }
  return [
    {
      id: 'default',
      name: t.defaultBoardName,
      relayPool: exits[0]?.relayPool ?? createDefaultRelayPool(),
      sharedEdges: collectFallbackSharedEdges(exits),
    },
  ]
}

interface TopologyState {
  subscriptions: SubscriptionSummary[]
  chainExits: ChainExit[]
  customGroups: CustomProxyGroup[]
  boards: WorkbenchBoard[]
  selectedBoardId: string
  excludedRelayNodes: string[]
  subscriptionExcludedNodes: string[]
  selectedExitId: string | null
  mutation: MutationState
  onSnapshotCommitted: ((snapshot: ChainSnapshot) => void) | null
  registerSnapshotHook: (fn: (snapshot: ChainSnapshot) => void) => void
  applySnapshot: (snapshot: ChainSnapshot) => void
  selectBoard: (boardId: string) => void
  selectExit: (exitId: string | null) => void
  selectBoardAndExit: (boardId: string, exitId: string | null) => void
  saveBoards: (boards: WorkbenchBoard[], exits: ChainExit[]) => Promise<boolean>
  upsertExit: (exit: ChainExit) => Promise<boolean>
  deleteExit: (exitId: string) => Promise<boolean>
  togglePause: (exitId: string, paused: boolean) => Promise<boolean>
  verifyExitIp: (exitId: string) => Promise<IpVerifyOutcome>
  toggleExcludedRelayNode: (
    sourceId: string,
    fingerprint: string,
  ) => Promise<boolean>
  restoreAllExcludedRelayNodes: () => Promise<boolean>
  setSubscriptionExcludedNodes: (excluded: string[]) => Promise<boolean>
  saveCustomGroups: (groups: CustomProxyGroup[]) => Promise<boolean>
  clearMutationError: () => void
}

export const useTopologyStore = create<TopologyState>((set, get) => ({
  subscriptions: [],
  chainExits: [],
  customGroups: [],
  boards: [
    {
      id: 'default',
      name: '默认拓扑组',
      relayPool: createDefaultRelayPool(),
      sharedEdges: [],
    },
  ],
  selectedBoardId: 'default',
  excludedRelayNodes: [],
  subscriptionExcludedNodes: [],
  selectedExitId: null,
  mutation: { status: 'idle' },
  onSnapshotCommitted: null,

  registerSnapshotHook: (fn) => set({ onSnapshotCommitted: fn }),

  applySnapshot: (snapshot) => {
    const exits = snapshot.workspace.chainExits
    const boards = normalizeBoards(snapshot.workspace.boards, exits)
    const curBoard = get().selectedBoardId
    const boardId = boards.some((b) => b.id === curBoard)
      ? curBoard
      : (boards[0]?.id ?? 'default')
    const boardExits = exits.filter(
      (e) =>
        e.boardId === boardId ||
        (!boards.some((b) => b.id === e.boardId) && boardId === boards[0]?.id),
    )
    const curExit = get().selectedExitId
    const nextSelected =
      curExit !== null && boardExits.some((e) => e.id === curExit)
        ? curExit
        : (boardExits[0]?.id ?? null)

    set({
      subscriptions: snapshot.subscriptions,
      chainExits: exits,
      customGroups: snapshot.workspace.customGroups,
      boards,
      selectedBoardId: boardId,
      excludedRelayNodes: snapshot.workspace.excludedRelayNodes,
      subscriptionExcludedNodes: snapshot.workspace.subscriptionExcludedNodes,
      selectedExitId: nextSelected,
    })
    useTelemetryStore.getState().replaceTelemetry(snapshot.telemetry)
  },

  selectBoard: (boardId) => {
    const exits = get().chainExits
    const boards = get().boards
    const boardExits = exits.filter(
      (e) =>
        e.boardId === boardId ||
        (!boards.some((b) => b.id === e.boardId) && boardId === boards[0]?.id),
    )
    set({
      selectedBoardId: boardId,
      selectedExitId: boardExits[0]?.id ?? null,
    })
  },

  selectExit: (exitId) => set({ selectedExitId: exitId }),
  selectBoardAndExit: (boardId, exitId) =>
    set({ selectedBoardId: boardId, selectedExitId: exitId }),
  clearMutationError: () => set({ mutation: { status: 'idle' } }),

  saveBoards: async (boards, exits) => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await saveWorkbenchBoards(boards, exits)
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
    try {
      const result = await verifyChainExitIp(exitId)
      return { ok: true, result }
    } catch (error) {
      return { ok: false, error: normalizeCommandError(error) }
    }
  },

  toggleExcludedRelayNode: async (sourceId, fingerprint) => {
    const token = `${sourceId}:${fingerprint}`
    const current = get().excludedRelayNodes
    const next = current.includes(token)
      ? current.filter((item) => item !== token)
      : [...current, token]
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await setExcludedRelayNodes(next)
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

  restoreAllExcludedRelayNodes: async () => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await setExcludedRelayNodes([])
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

  setSubscriptionExcludedNodes: async (excluded) => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await setSubscriptionExcludedNodes(excluded)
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

  saveCustomGroups: async (groups) => {
    set({ mutation: { status: 'saving' } })
    try {
      const snap = await saveCustomProxyGroups(groups)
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
}))
