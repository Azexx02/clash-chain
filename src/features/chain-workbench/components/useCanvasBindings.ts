import { useReactFlow } from '@xyflow/react'
import { type RefObject, useCallback, useEffect, useRef } from 'react'

import type { ChainExit, ManualEdgePriority } from '@/api/chain'
import type { WorkbenchEdge } from '@/features/chain-workbench/layout'
import {
  isModifierPressed,
  usePreferencesStore,
} from '@/stores/preferencesStore'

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
  onUndo: () => void
  onCollapseAll: () => void
  onCreateBoard: () => void
  onToggleExpand: (expandKey: string) => void
  onRemoveRelay: (tier: 1 | 2, sourceKey: string) => void
  onDeleteEdge: (edgeIds: string[]) => void
  onTogglePriority: (
    edgeIds: string[],
    nextPriority: ManualEdgePriority,
  ) => void
}

export function useWorkbenchContextEvents({
  selectedExit,
  onUndo,
  onCollapseAll,
  onCreateBoard,
  onToggleExpand,
  onRemoveRelay,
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
        case 'deleteEdge':
          if (Array.isArray(detail.edgeIds)) {
            onDeleteEdge(detail.edgeIds.map(String))
          }
          break
        case 'togglePriority':
          if (Array.isArray(detail.edgeIds) && selectedExit) {
            const ids = detail.edgeIds.map(String)
            const cur = selectedExit.manualRoute.edges.find((e) =>
              ids.includes(e.id),
            )?.priority
            onTogglePriority(ids, cur === 'priority' ? 'backup' : 'priority')
          }
          break
      }
    }
    window.addEventListener('workbench:ctx-action', onCtx)
    return () => window.removeEventListener('workbench:ctx-action', onCtx)
  }, [
    fitView,
    onCollapseAll,
    onCreateBoard,
    onDeleteEdge,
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
  onDeleteEdge: (edgeIds: string[]) => void,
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
          onDeleteEdge(matched.edgeIds)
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
