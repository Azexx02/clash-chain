import type { Connection } from '@xyflow/react'
import { useCallback, useState } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  ManualEdgePriority,
  ManualGraphEdge,
  RelayPoolConfig,
  SubscriptionSummary,
  WorkbenchBoard,
} from '@/api/chain'
import {
  buildTargetExitConnection,
  useCanvasHotkeysBind,
  useModifierKeyRef,
} from '@/features/chain-workbench/components/useCanvasBindings'
import { isValidDagConnection } from '@/features/chain-workbench/dagMutations'
import type { WorkbenchEdge } from '@/features/chain-workbench/layout'
import {
  connectGraphEdge,
  removeMemberFromBoardPackage,
  removeRelaySourceFromPoolAndExits,
  splitSharedAndExitEdges,
  syncBoardSharedEdgesToExits,
} from '@/features/chain-workbench/mutations'
import { applyBoardEdgeUpdate } from '@/features/chain-workbench/packageMutations'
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
  customGroups: CustomProxyGroup[]
  selectedExit: ChainExit | null
  selectedExitId: string | null
  onSelectExit: (exitId: string | null) => void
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
  customGroups,
  selectedExit,
  selectedExitId,
  onSelectExit,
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
    (updatedExit: ChainExit, nextPool: RelayPoolConfig) => {
      const nextShared = splitSharedAndExitEdges(
        updatedExit.manualRoute.edges,
      ).sharedEdges
      const syncedExits = syncBoardSharedEdgesToExits(
        nextShared,
        boardExits.map((e) =>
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
    (edgeIds: string[], ownerExitId?: string) => {
      const updated = applyBoardEdgeUpdate({
        boards,
        activeBoard,
        allExits,
        boardExits,
        edgeIds,
        ownerExitId,
        mode: 'delete',
      })
      if (!updated) return
      commitSnapshot(updated.nextBoards, updated.nextExits)
      setSelectedEdgeId(null)
    },
    [activeBoard, allExits, boardExits, boards, commitSnapshot],
  )

  const handleTogglePriority = useCallback(
    (
      edgeIds: string[],
      nextPriority: ManualEdgePriority,
      ownerExitId?: string,
    ) => {
      const updated = applyBoardEdgeUpdate({
        boards,
        activeBoard,
        allExits,
        boardExits,
        edgeIds,
        ownerExitId,
        mode: { priority: nextPriority },
      })
      if (!updated) return
      commitSnapshot(updated.nextBoards, updated.nextExits)
    },
    [activeBoard, allExits, boardExits, boards, commitSnapshot],
  )

  const checkConnection = useCallback(
    (conn: Connection | WorkbenchEdge) =>
      selectedExit
        ? isValidDagConnection(
            conn,
            selectedExit,
            boardExits,
            subscriptions,
            undefined,
            customGroups,
          )
        : false,
    [boardExits, customGroups, selectedExit, subscriptions],
  )

  const handleConnect = useCallback(
    (conn: Connection) => {
      if (!selectedExit || !conn.source || !conn.target) return
      if (
        !isValidDagConnection(
          conn,
          selectedExit,
          boardExits,
          subscriptions,
          undefined,
          customGroups,
        )
      ) {
        return
      }
      const priority: ManualEdgePriority = modifierHeldRef.current
        ? 'priority'
        : 'backup'
      const targetExit = boardExits.find(
        (e) => exitCanvasNodeId(e.id) === conn.target,
      )
      if (targetExit) {
        const result = buildTargetExitConnection({
          conn,
          boards,
          activeBoard,
          allExits,
          boardExits,
          selectedExit,
          targetExit,
          subscriptions,
          customGroups,
          priority,
        })
        if (result) commitSnapshot(result.nextBoards, result.nextExits)
        return
      }
      const wired = connectGraphEdge(
        selectedExit,
        conn,
        boardExits,
        subscriptions,
        priority,
        undefined,
        undefined,
        customGroups,
      )
      commitBoardExitWithSharedSync(wired, activeBoard.relayPool)
    },
    [
      activeBoard,
      allExits,
      boardExits,
      boards,
      commitBoardExitWithSharedSync,
      commitSnapshot,
      customGroups,
      modifierHeldRef,
      selectedExit,
      subscriptions,
    ],
  )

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
    handleCollapseAll,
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
