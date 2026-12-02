import type { Connection } from '@xyflow/react'
import { useCallback, useState } from 'react'

import type {
  ChainExit,
  ManualEdgePriority,
  ManualGraphEdge,
  RelayPoolConfig,
  SubscriptionSummary,
  WorkbenchBoard,
} from '@/api/chain'
import {
  useCanvasHotkeysBind,
  useModifierKeyRef,
  useWorkbenchContextEvents,
} from '@/features/chain-workbench/components/useCanvasBindings'
import {
  isValidDagConnection,
  resolveCanvasNode,
} from '@/features/chain-workbench/dagMutations'
import type { WorkbenchEdge } from '@/features/chain-workbench/layout'
import {
  addRelaySourceToPool,
  connectGraphEdge,
  removeGraphEdges,
  removeMemberFromBoardPackage,
  removeRelaySourceFromPoolAndExits,
  setGraphEdgesPriority,
  splitSharedAndExitEdges,
  syncBoardSharedEdgesToExits,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import { exitCanvasNodeId } from '@/features/chain-workbench/swimlaneItems'

const MAX_UNDO_STEPS = 20

interface UndoSnapshot {
  boards: WorkbenchBoard[]
  exits: ChainExit[]
  selectedExitId: string | null
}

interface UseCanvasActionsParams {
  boards: WorkbenchBoard[]
  activeBoard: WorkbenchBoard
  allExits: ChainExit[]
  boardExits: ChainExit[]
  subscriptions: SubscriptionSummary[]
  selectedExit: ChainExit | null
  selectedExitId: string | null
  onSelectExit: (exitId: string | null) => void
  onCreateBoard: () => void
  onSaveBoards: (
    boards: WorkbenchBoard[],
    exits: ChainExit[],
  ) => Promise<boolean>
}

export function useCanvasActions({
  boards,
  activeBoard,
  allExits,
  boardExits,
  subscriptions,
  selectedExit,
  selectedExitId,
  onSelectExit,
  onCreateBoard,
  onSaveBoards,
}: UseCanvasActionsParams) {
  const modifierHeldRef = useModifierKeyRef()
  const [expandedCapsules, setExpandedCapsules] = useState<Set<string>>(
    () => new Set(),
  )
  const [undoStack, setUndoStack] = useState<UndoSnapshot[]>([])
  const [selectedEdgeId, setSelectedEdgeId] = useState<string | null>(null)

  const commitSnapshot = useCallback(
    (nextBoards: WorkbenchBoard[], nextExits: ChainExit[]) => {
      setUndoStack((prev) => [
        ...prev.slice(-(MAX_UNDO_STEPS - 1)),
        { boards, exits: allExits, selectedExitId },
      ])
      void onSaveBoards(nextBoards, nextExits)
    },
    [allExits, boards, onSaveBoards, selectedExitId],
  )

  const mutateActivePool = useCallback(
    (
      updater: (
        pool: RelayPoolConfig,
        sharedEdges: ManualGraphEdge[],
        exits: ChainExit[],
      ) => {
        nextPool: RelayPoolConfig
        nextSharedEdges: ManualGraphEdge[]
        nextExits: ChainExit[]
      },
    ) => {
      const {
        nextPool,
        nextSharedEdges,
        nextExits: updatedBoardExits,
      } = updater(activeBoard.relayPool, activeBoard.sharedEdges, boardExits)
      const byId = new Map(updatedBoardExits.map((e) => [e.id, e]))
      const nextBoards = boards.map((b) =>
        b.id === activeBoard.id
          ? { ...b, relayPool: nextPool, sharedEdges: nextSharedEdges }
          : b,
      )
      commitSnapshot(
        nextBoards,
        allExits.map((e) => byId.get(e.id) ?? e),
      )
    },
    [activeBoard, allExits, boardExits, boards, commitSnapshot],
  )

  const commitBoardExitWithSharedSync = useCallback(
    (
      updatedExit: ChainExit,
      nextPool: RelayPoolConfig,
      overrideExits?: ChainExit[],
    ) => {
      const baseExits = overrideExits ?? boardExits
      const nextShared = splitSharedAndExitEdges(
        updatedExit.manualRoute.edges,
      ).sharedEdges
      const syncedExits = syncBoardSharedEdgesToExits(
        nextShared,
        baseExits.map((e) =>
          e.id === updatedExit.id ? updatedExit : { ...e, relayPool: nextPool },
        ),
      )
      const byId = new Map(syncedExits.map((e) => [e.id, e]))
      const nextBoards = boards.map((b) =>
        b.id === activeBoard.id
          ? { ...b, relayPool: nextPool, sharedEdges: nextShared }
          : b,
      )
      commitSnapshot(
        nextBoards,
        allExits.map((e) => byId.get(e.id) ?? e),
      )
    },
    [activeBoard.id, allExits, boardExits, boards, commitSnapshot],
  )

  const handleUndo = useCallback(() => {
    setUndoStack((prev) => {
      if (prev.length === 0) return prev
      const snap = prev[prev.length - 1]
      if (snap) {
        onSelectExit(snap.selectedExitId)
        void onSaveBoards(snap.boards, snap.exits)
      }
      setSelectedEdgeId(null)
      return prev.slice(0, -1)
    })
  }, [onSaveBoards, onSelectExit])

  const handleToggleExpand = useCallback((expandKey: string) => {
    setExpandedCapsules((prev) => {
      const next = new Set(prev)
      if (next.has(expandKey)) next.delete(expandKey)
      else next.add(expandKey)
      return next
    })
  }, [])

  const handleCollapseAll = useCallback(
    () => setExpandedCapsules(new Set()),
    [],
  )

  const handleRemoveRelay = useCallback(
    (tier: 1 | 2, sourceKey: string) =>
      mutateActivePool((pool, shared, exits) =>
        removeRelaySourceFromPoolAndExits(pool, shared, exits, tier, sourceKey),
      ),
    [mutateActivePool],
  )

  const handleRemoveMember = useCallback(
    (tier: 1 | 2, sourceKey: string, fp: string) =>
      mutateActivePool((pool, shared, exits) =>
        removeMemberFromBoardPackage(pool, shared, exits, tier, sourceKey, fp),
      ),
    [mutateActivePool],
  )

  const handleDeleteEdge = useCallback(
    (edgeIds: string[]) => {
      if (!selectedExit || edgeIds.length === 0) return
      const nextExit = removeGraphEdges(selectedExit, edgeIds)
      commitBoardExitWithSharedSync(nextExit, activeBoard.relayPool)
      setSelectedEdgeId(null)
    },
    [activeBoard.relayPool, commitBoardExitWithSharedSync, selectedExit],
  )

  const handleTogglePriority = useCallback(
    (edgeIds: string[], nextPriority: ManualEdgePriority) => {
      if (!selectedExit || edgeIds.length === 0) return
      const nextExit = setGraphEdgesPriority(
        selectedExit,
        edgeIds,
        nextPriority,
      )
      commitBoardExitWithSharedSync(nextExit, activeBoard.relayPool)
    },
    [activeBoard.relayPool, commitBoardExitWithSharedSync, selectedExit],
  )

  const checkConnection = useCallback(
    (conn: Connection | WorkbenchEdge) =>
      selectedExit
        ? isValidDagConnection(conn, selectedExit, boardExits, subscriptions)
        : false,
    [boardExits, selectedExit, subscriptions],
  )

  const handleConnect = useCallback(
    (conn: Connection) => {
      if (!selectedExit || !conn.source || !conn.target) return
      if (
        !isValidDagConnection(conn, selectedExit, boardExits, subscriptions)
      ) {
        return
      }
      const priority: ManualEdgePriority = modifierHeldRef.current
        ? 'priority'
        : 'backup'
      const targetExit = boardExits.find(
        (e) => exitCanvasNodeId(e.id) === conn.target,
      )
      if (targetExit && targetExit.id !== selectedExit.id) {
        const src = resolveCanvasNode(
          activeBoard.relayPool,
          conn.source,
          boardExits,
          subscriptions,
          targetExit.exitNode,
        )
        const nextPool = src?.relayItem
          ? addRelaySourceToPool(
              activeBoard.relayPool,
              src.tier ?? 1,
              src.relayItem,
            )
          : activeBoard.relayPool
        const syncedExits = syncPoolToBoardExits(nextPool, boardExits)
        const updatedTarget = syncedExits.find((e) => e.id === targetExit.id)
        if (!updatedTarget) return
        const wired = connectGraphEdge(
          updatedTarget,
          conn,
          syncedExits,
          subscriptions,
          priority,
          src?.endpoint,
        )
        commitBoardExitWithSharedSync(wired, nextPool, syncedExits)
        onSelectExit(targetExit.id)
        return
      }
      const wired = connectGraphEdge(
        selectedExit,
        conn,
        boardExits,
        subscriptions,
        priority,
      )
      commitBoardExitWithSharedSync(wired, activeBoard.relayPool)
    },
    [
      activeBoard.relayPool,
      boardExits,
      commitBoardExitWithSharedSync,
      modifierHeldRef,
      onSelectExit,
      selectedExit,
      subscriptions,
    ],
  )

  useWorkbenchContextEvents({
    selectedExit,
    onUndo: handleUndo,
    onCollapseAll: handleCollapseAll,
    onCreateBoard,
    onToggleExpand: handleToggleExpand,
    onRemoveRelay: handleRemoveRelay,
    onDeleteEdge: handleDeleteEdge,
    onTogglePriority: handleTogglePriority,
  })

  const bindEdgeHotkeys = useCanvasHotkeysBind(
    undoStack.length,
    selectedEdgeId,
    handleUndo,
    handleDeleteEdge,
  )

  return {
    expandedCapsules,
    canUndo: undoStack.length > 0,
    selectedEdgeId,
    setSelectedEdgeId,
    mutateActivePool,
    handleUndo,
    handleToggleExpand,
    handleRemoveRelay,
    handleRemoveMember,
    handleDeleteEdge,
    handleTogglePriority,
    checkConnection,
    handleConnect,
    bindEdgeHotkeys,
  }
}
