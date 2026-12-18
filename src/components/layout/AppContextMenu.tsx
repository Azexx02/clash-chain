import {
  ChevronRight,
  Clipboard,
  Copy,
  Maximize2,
  Minimize2,
  PackagePlus,
  Pencil,
  Plus,
  RefreshCw,
  Scissors,
  Star,
  Trash2,
  Undo2,
} from 'lucide-react'
import { type ComponentType, useEffect, useState } from 'react'
import { createPortal } from 'react-dom'

import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

interface MenuEntry {
  id: string
  label: string
  icon: ComponentType<{ className?: string }>
  danger?: boolean
  onSelect: () => void
}

interface MenuState {
  x: number
  y: number
  entries: MenuEntry[]
}

function dispatchWorkbenchCtxAction(detail: Record<string, unknown>) {
  window.dispatchEvent(new CustomEvent('workbench:ctx-action', { detail }))
}

export function AppContextMenu() {
  const t = useT()
  const hydrateAll = useRoutingStore((s) => s.hydrateAll)
  const [menu, setMenu] = useState<MenuState | null>(null)

  useEffect(() => {
    const close = () => setMenu(null)
    const onContextMenu = (event: MouseEvent) => {
      event.preventDefault()
      const target = event.target instanceof Element ? event.target : null
      const entries: MenuEntry[] = []

      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement
      ) {
        const el = target
        entries.push(
          {
            id: 'cut',
            label: t.ctxCut,
            icon: Scissors,
            onSelect: () => {
              el.focus()
              document.execCommand('cut')
            },
          },
          {
            id: 'copy',
            label: t.ctxCopy,
            icon: Copy,
            onSelect: () => {
              el.focus()
              document.execCommand('copy')
            },
          },
          {
            id: 'paste',
            label: t.ctxPaste,
            icon: Clipboard,
            onSelect: () => {
              el.focus()
              void navigator.clipboard
                ?.readText()
                .then((txt) => {
                  const start = el.selectionStart ?? el.value.length
                  const end = el.selectionEnd ?? el.value.length
                  el.setRangeText(txt, start, end, 'end')
                  el.dispatchEvent(new Event('input', { bubbles: true }))
                })
                .catch(() => {})
            },
          },
          {
            id: 'select-all',
            label: t.ctxSelectAll,
            icon: ChevronRight,
            onSelect: () => {
              el.focus()
              el.select()
            },
          },
        )
      } else {
        const edgeEl = target?.closest('[data-ctx="edge"]')
        const relayEl = target?.closest('[data-ctx="relay"]')
        const canvasEl = target?.closest('[data-ctx="canvas"]')
        const selectedText = window.getSelection()?.toString() ?? ''

        if (selectedText.trim().length > 0) {
          entries.push({
            id: 'copy-text',
            label: t.ctxCopy,
            icon: Copy,
            onSelect: () => {
              if (navigator.clipboard?.writeText) {
                void navigator.clipboard.writeText(selectedText).catch(() => {
                  document.execCommand('copy')
                })
              } else {
                document.execCommand('copy')
              }
            },
          })
        } else if (edgeEl) {
          const rawIds = edgeEl.getAttribute('data-edge-ids') ?? ''
          const ownerExitId =
            edgeEl.getAttribute('data-owner-exit-id') || undefined
          const edgeIds = rawIds.split(',').filter(Boolean)
          if (edgeIds.length > 0) {
            entries.push(
              {
                id: 'toggle-priority',
                label: t.ctxTogglePriority,
                icon: Star,
                onSelect: () =>
                  dispatchWorkbenchCtxAction({
                    action: 'togglePriority',
                    edgeIds,
                    ownerExitId,
                  }),
              },
              {
                id: 'delete-edge',
                label: t.ctxDeleteEdge,
                icon: Trash2,
                danger: true,
                onSelect: () =>
                  dispatchWorkbenchCtxAction({
                    action: 'deleteEdge',
                    edgeIds,
                    ownerExitId,
                  }),
              },
            )
          }
        } else if (relayEl) {
          const expandKey = relayEl.getAttribute('data-expand-key') ?? ''
          const tier = Number(relayEl.getAttribute('data-tier') ?? '1')
          const sourceKey = relayEl.getAttribute('data-source-key') ?? ''
          const sourceKind = relayEl.getAttribute('data-source-kind') ?? ''
          const canEditPkg =
            relayEl.getAttribute('data-can-edit-pkg') === 'true'
          if (expandKey) {
            entries.push({
              id: 'toggle-expand',
              label: t.ctxToggleExpand,
              icon: ChevronRight,
              onSelect: () =>
                dispatchWorkbenchCtxAction({
                  action: 'toggleExpand',
                  expandKey,
                }),
            })
          }
          if (canEditPkg && sourceKey) {
            entries.push({
              id: 'edit-custom-pkg',
              label: t.ctxEditCustomPackage,
              icon: Pencil,
              onSelect: () =>
                dispatchWorkbenchCtxAction({
                  action: 'editCustomPackage',
                  tier,
                  sourceKey,
                }),
            })
          }
          if (sourceKind && sourceKind !== 'node' && sourceKey) {
            entries.push({
              id: 'duplicate-relay',
              label: t.ctxDuplicatePackage,
              icon: Copy,
              onSelect: () =>
                dispatchWorkbenchCtxAction({
                  action: 'duplicateRelay',
                  tier,
                  sourceKey,
                }),
            })
          }
          if (sourceKey) {
            entries.push({
              id: 'remove-relay',
              label: t.ctxRemoveFromBoard,
              icon: Trash2,
              danger: true,
              onSelect: () =>
                dispatchWorkbenchCtxAction({
                  action: 'removeRelay',
                  tier,
                  sourceKey,
                }),
            })
          }
        } else if (canvasEl) {
          entries.push(
            {
              id: 'undo',
              label: t.ctxUndo,
              icon: Undo2,
              onSelect: () => dispatchWorkbenchCtxAction({ action: 'undo' }),
            },
            {
              id: 'fit-view',
              label: t.ctxFitView,
              icon: Maximize2,
              onSelect: () => dispatchWorkbenchCtxAction({ action: 'fitView' }),
            },
            {
              id: 'collapse-all',
              label: t.ctxCollapseAll,
              icon: Minimize2,
              onSelect: () =>
                dispatchWorkbenchCtxAction({ action: 'collapseAll' }),
            },
            {
              id: 'new-custom-pkg',
              label: t.ctxNewCustomPackage,
              icon: PackagePlus,
              onSelect: () =>
                dispatchWorkbenchCtxAction({ action: 'newCustomPackage' }),
            },
            {
              id: 'new-board',
              label: t.ctxNewBoard,
              icon: Plus,
              onSelect: () =>
                dispatchWorkbenchCtxAction({ action: 'newBoard' }),
            },
          )
        } else {
          entries.push({
            id: 'refresh',
            label: t.ctxRefresh,
            icon: RefreshCw,
            onSelect: () => {
              void hydrateAll()
            },
          })
        }
      }

      if (entries.length === 0) return
      const clampedX = Math.min(event.clientX, window.innerWidth - 208)
      const clampedY = Math.min(
        event.clientY,
        window.innerHeight - (entries.length * 34 + 16),
      )
      setMenu({
        x: Math.max(8, clampedX),
        y: Math.max(8, clampedY),
        entries,
      })
    }

    const onClosePointer = (event: MouseEvent) => {
      if (
        event.target instanceof Element &&
        event.target.closest('[data-app-context-menu]')
      ) {
        return
      }
      setMenu(null)
    }
    window.addEventListener('contextmenu', onContextMenu)
    window.addEventListener('pointerdown', onClosePointer)
    window.addEventListener('click', onClosePointer)
    window.addEventListener('blur', close)
    return () => {
      window.removeEventListener('contextmenu', onContextMenu)
      window.removeEventListener('pointerdown', onClosePointer)
      window.removeEventListener('click', onClosePointer)
      window.removeEventListener('blur', close)
    }
  }, [hydrateAll, t])

  if (!menu || typeof document === 'undefined') return null

  return createPortal(
    <div
      data-app-context-menu="true"
      style={{ left: menu.x, top: menu.y }}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.preventDefault()}
      onClick={(e) => e.stopPropagation()}
      className="pointer-events-auto fixed z-[9999] min-w-44 rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-md"
    >
      {menu.entries.map((entry) => {
        const Icon = entry.icon
        return (
          <button
            key={entry.id}
            type="button"
            onClick={() => {
              setMenu(null)
              entry.onSelect()
            }}
            className={`flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs transition-colors hover:bg-accent hover:text-accent-foreground ${
              entry.danger ? 'text-destructive hover:text-destructive' : ''
            }`}
          >
            <Icon className="h-3.5 w-3.5 shrink-0" />
            <span>{entry.label}</span>
          </button>
        )
      })}
    </div>,
    document.body,
  )
}
