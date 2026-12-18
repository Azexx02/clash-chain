import { type Connection, useReactFlow } from '@xyflow/react'
import { type RefObject, useCallback, useEffect, useRef } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  ManualEdgePriority,
  SubscriptionSummary,
  WorkbenchBoard,
} from '@/api/chain'
import { resolveCanvasNode } from '@/features/chain-workbench/dagMutations'
import type { WorkbenchEdge } from '@/features/chain-workbench/layout'
import {
  addRelaySourceToPool,
  connectGraphEdge,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import {
  isModifierPressed,
  usePreferencesStore,
} from '@/stores/preferencesStore'

export function buildTargetExitConnection(params: {
  conn: Connection
  boards: WorkbenchBoard[]
  activeBoard: WorkbenchBoard
  allExits: ChainExit[]
  boardExits: ChainExit[]
  selectedExit: ChainExit
  targetExit: ChainExit
  subscriptions: SubscriptionSummary[]
  customGroups: CustomProxyGroup[]
  priority: ManualEdgePriority
}): { nextBoards: WorkbenchBoard[]; nextExits: ChainExit[] } | null {
  const {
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
  } = params
  if (!conn.source || !conn.target) return null
  const src = resolveCanvasNode(
    activeBoard.relayPool,
    conn.source,
    boardExits,
    subscriptions,
    targetExit.exitNode,
    undefined,
    customGroups,
  )
  const nextPool =
    targetExit.id !== selectedExit.id && src?.relayItem
      ? addRelaySourceToPool(
          activeBoard.relayPool,
          src.tier ?? 1,
          src.relayItem,
        )
      : activeBoard.relayPool
  const syncedExits =
    nextPool === activeBoard.relayPool
      ? boardExits
      : syncPoolToBoardExits(nextPool, boardExits)
  const updatedTarget = syncedExits.find((e) => e.id === targetExit.id)
  if (!updatedTarget) return null
  const wired = connectGraphEdge(
    updatedTarget,
    conn,
    syncedExits,
    subscriptions,
    priority,
    src?.endpoint,
    undefined,
    customGroups,
  )
  const byId = new Map(syncedExits.map((e) => [e.id, e]))
  byId.set(wired.id, wired)
  const nextBoards =
    nextPool === activeBoard.relayPool
      ? boards
      : boards.map((b) =>
          b.id === activeBoard.id ? { ...b, relayPool: nextPool } : b,
        )
  return { nextBoards, nextExits: allExits.map((e) => byId.get(e.id) ?? e) }
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  const tag = target.tagName
  return (
    tag === 'INPUT' ||
    tag === 'TEXTAREA' ||
    tag === 'SELECT' ||
    target.isContentEditable
  )
}

export function useModifierKeyRef(): RefObject<boolean> {
  const priorityModifier = usePreferencesStore((s) => s.priorityModifier)
  const modifierHeldRef = useRef(false)

  useEffect(() => {
    const syncMod = (e: KeyboardEvent | MouseEvent | PointerEvent) => {
      modifierHeldRef.current = isModifierPressed(e, priorityModifier)
    }
    const reset = () => {
      modifierHeldRef.current = false
    }
    window.addEventListener('keydown', syncMod)
    window.addEventListener('keyup', syncMod)
    window.addEventListener('pointerdown', syncMod, true)
    window.addEventListener('blur', reset)
    return () => {
      window.removeEventListener('keydown', syncMod)
      window.removeEventListener('keyup', syncMod)
      window.removeEventListener('pointerdown', syncMod, true)
      window.removeEventListener('blur', reset)
    }
  }, [priorityModifier])

  return modifierHeldRef
}

interface CtxListenerParams {
  selectedExit: ChainExit | null
  boardExits: ChainExit[]
  onUndo: () => void
  onCollapseAll: () => void
  onCreateBoard: () => void
  onToggleExpand: (expandKey: string) => void
  onRemoveRelay: (tier: 1 | 2, sourceKey: string) => void
  onDuplicateRelay: (tier: 1 | 2, sourceKey: string) => void
  onEditCustomPackage: (tier: 1 | 2, sourceKey: string) => void
  onNewCustomPackage: () => void
  onDeleteEdge: (edgeIds: string[], ownerExitId?: string) => void
  onTogglePriority: (
    edgeIds: string[],
    nextPriority: ManualEdgePriority,
    ownerExitId?: string,
  ) => void
}

export function useWorkbenchContextEvents({
  selectedExit,
  boardExits,
  onUndo,
  onCollapseAll,
  onCreateBoard,
  onToggleExpand,
  onRemoveRelay,
  onDuplicateRelay,
  onEditCustomPackage,
  onNewCustomPackage,
  onDeleteEdge,
  onTogglePriority,
}: CtxListenerParams) {
  const { fitView } = useReactFlow()

  useEffect(() => {
    const onCtx = (ev: Event) => {
      const detail = (ev as CustomEvent<Record<string, unknown>>).detail
      if (!detail) return
      switch (detail.action) {
        case 'undo':
          onUndo()
          break
        case 'fitView':
          void fitView({ padding: 0.16, duration: 200 })
          break
        case 'collapseAll':
          onCollapseAll()
          break
        case 'newBoard':
          onCreateBoard()
          break
        case 'toggleExpand':
          if (typeof detail.expandKey === 'string') {
            onToggleExpand(detail.expandKey)
          }
          break
        case 'removeRelay':
          if (typeof detail.sourceKey === 'string') {
            onRemoveRelay(detail.tier === 2 ? 2 : 1, detail.sourceKey)
          }
          break
        case 'duplicateRelay':
          if (typeof detail.sourceKey === 'string') {
            onDuplicateRelay(detail.tier === 2 ? 2 : 1, detail.sourceKey)
          }
          break
        case 'editCustomPackage':
          if (typeof detail.sourceKey === 'string') {
            onEditCustomPackage(detail.tier === 2 ? 2 : 1, detail.sourceKey)
          }
          break
        case 'newCustomPackage':
          onNewCustomPackage()
          break
        case 'deleteEdge':
          if (Array.isArray(detail.edgeIds)) {
            const ownerExitId =
              typeof detail.ownerExitId === 'string' && detail.ownerExitId
                ? detail.ownerExitId
                : undefined
            onDeleteEdge(detail.edgeIds.map(String), ownerExitId)
          }
          break
        case 'togglePriority':
          if (Array.isArray(detail.edgeIds)) {
            const ids = detail.edgeIds.map(String)
            const ownerExitId =
              typeof detail.ownerExitId === 'string' && detail.ownerExitId
                ? detail.ownerExitId
                : undefined
            const ownerExit = ownerExitId
              ? (boardExits.find((e) => e.id === ownerExitId) ?? selectedExit)
              : selectedExit
            const cur =
              ownerExit?.manualRoute.edges.find((e) => ids.includes(e.id))
                ?.priority ??
              boardExits
                .flatMap((e) => e.manualRoute.edges)
                .find((e) => ids.includes(e.id))?.priority
            onTogglePriority(
              ids,
              cur === 'priority' ? 'backup' : 'priority',
              ownerExitId,
            )
          }
          break
      }
    }
    window.addEventListener('workbench:ctx-action', onCtx)
    return () => window.removeEventListener('workbench:ctx-action', onCtx)
  }, [
    boardExits,
    fitView,
    onCollapseAll,
    onCreateBoard,
    onDeleteEdge,
    onDuplicateRelay,
    onEditCustomPackage,
    onNewCustomPackage,
    onRemoveRelay,
    onToggleExpand,
    onTogglePriority,
    onUndo,
    selectedExit,
  ])
}

export function useCanvasHotkeysBind(
  undoCount: number,
  selectedEdgeId: string | null,
  onUndo: () => void,
  onDeleteEdge: (edgeIds: string[], ownerExitId?: string) => void,
) {
  return useCallback(
    (edges: WorkbenchEdge[]) => (event: KeyboardEvent) => {
      if (isEditableTarget(event.target)) return
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'z') {
        if (undoCount > 0) {
          event.preventDefault()
          onUndo()
        }
        return
      }
      if (
        (event.key === 'Delete' || event.key === 'Backspace') &&
        selectedEdgeId
      ) {
        const matched = edges.find((e) => e.id === selectedEdgeId)?.data
        if (matched?.deletable && matched.edgeIds?.length) {
          event.preventDefault()
          onDeleteEdge(matched.edgeIds, matched.ownerExitId)
        }
      }
    },
    [onDeleteEdge, onUndo, selectedEdgeId, undoCount],
  )
}

export function useEdgeHotkeyEffect(
  edges: WorkbenchEdge[],
  bindEdgeHotkeys: (edges: WorkbenchEdge[]) => (event: KeyboardEvent) => void,
) {
  useEffect(() => {
    const handler = bindEdgeHotkeys(edges)
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [bindEdgeHotkeys, edges])
}
