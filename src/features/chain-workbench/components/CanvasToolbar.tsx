import { Layers, PackagePlus, Pencil, Plus, Undo2, X } from 'lucide-react'
import { useState } from 'react'

import type { WorkbenchBoard } from '@/api/chain'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { modifierLabel, usePreferencesStore } from '@/stores/preferencesStore'

interface CanvasToolbarProps {
  boards: WorkbenchBoard[]
  selectedBoardId: string
  canUndo: boolean
  activeRouteText: string | null
  activeRouteRttMs: number | null
  onSelectBoard: (boardId: string) => void
  onCreateBoard: () => void
  onCreatePackage?: () => void
  onRenameBoard: (boardId: string, nextName: string) => void
  onDeleteBoard: (boardId: string) => void
  onUndo: () => void
}

function rttToneClass(rtt: number | null): string {
  if (rtt === null) return 'text-muted-foreground'
  if (rtt < 150) return 'text-success'
  if (rtt < 350) return 'text-warning'
  return 'text-destructive'
}

export function CanvasToolbar({
  boards,
  selectedBoardId,
  canUndo,
  activeRouteText,
  activeRouteRttMs,
  onSelectBoard,
  onCreateBoard,
  onCreatePackage,
  onRenameBoard,
  onDeleteBoard,
  onUndo,
}: CanvasToolbarProps) {
  const t = useT()
  const priorityModifier = usePreferencesStore((s) => s.priorityModifier)
  const modName = modifierLabel(priorityModifier)
  const [editingBoardId, setEditingBoardId] = useState<string | null>(null)
  const [draftName, setDraftName] = useState('')

  const startRename = (board: WorkbenchBoard) => {
    setEditingBoardId(board.id)
    setDraftName(board.name)
  }

  const commitRename = () => {
    if (!editingBoardId) return
    const trimmed = draftName.trim()
    if (trimmed) {
      onRenameBoard(editingBoardId, trimmed)
    }
    setEditingBoardId(null)
  }

  return (
    <div className="flex flex-col gap-1.5 border-b border-border bg-card/60 px-4 py-2 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <div className="flex flex-wrap items-center gap-1">
            <span className="text-[11px] text-muted-foreground">
              {t.boardPrefix}
            </span>
            {boards.map((board) => {
              const active = board.id === selectedBoardId
              const isEditing = editingBoardId === board.id
              return (
                <div
                  key={board.id}
                  className={cn(
                    'inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors',
                    active
                      ? 'border-primary bg-primary/10 text-primary'
                      : 'border-border bg-background text-muted-foreground hover:border-primary/40 hover:text-foreground',
                  )}
                >
                  {isEditing ? (
                    <input
                      autoFocus
                      value={draftName}
                      onChange={(e) => setDraftName(e.target.value)}
                      onBlur={commitRename}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') commitRename()
                        else if (e.key === 'Escape') setEditingBoardId(null)
                      }}
                      className="h-4 w-24 rounded border border-primary/50 bg-background px-1 text-[11px] text-foreground outline-none"
                    />
                  ) : (
                    <>
                      <button
                        type="button"
                        onClick={() => onSelectBoard(board.id)}
                        onDoubleClick={() => startRename(board)}
                        className="inline-flex items-center gap-1"
                        title={active ? t.renameBoardTip : undefined}
                      >
                        <Layers className="h-2.5 w-2.5 shrink-0" />
                        <span className="max-w-28 truncate">{board.name}</span>
                      </button>
                      {active ? (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation()
                            startRename(board)
                          }}
                          className="rounded p-0.5 text-muted-foreground hover:bg-primary/15 hover:text-primary"
                          title={t.renameBoardTip}
                        >
                          <Pencil className="h-2.5 w-2.5" />
                        </button>
                      ) : null}
                    </>
                  )}
                  {boards.length > 1 && !isEditing ? (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation()
                        onDeleteBoard(board.id)
                      }}
                      className="rounded p-0.5 text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                      title={t.deleteBoardTip}
                    >
                      <X className="h-2.5 w-2.5" />
                    </button>
                  ) : null}
                </div>
              )
            })}
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={onCreateBoard}
              className="h-6 gap-1 px-1.5 text-[11px]"
            >
              <Plus className="h-3 w-3" />
              <span>{t.newBoard}</span>
            </Button>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {activeRouteText ? (
            <div
              className="flex max-w-80 items-center gap-1.5 rounded-md border border-border bg-background/90 px-2 py-0.5 text-[11px]"
              title={activeRouteText}
            >
              <span className="shrink-0 text-muted-foreground">
                {t.toolbarActiveRoutePrefix}
              </span>
              <span className="truncate font-medium text-foreground">
                {activeRouteText}
              </span>
              <span
                className={cn(
                  'shrink-0 font-mono font-semibold tabular-nums',
                  rttToneClass(activeRouteRttMs),
                )}
              >
                {activeRouteRttMs !== null ? `${activeRouteRttMs}ms` : '—'}
              </span>
            </div>
          ) : null}
          <span className="hidden text-[11px] text-muted-foreground 2xl:inline">
            {t.legendColor} · {t.legendFlow} · {modName}
            {t.legendPrioritySuffix}
          </span>
          {onCreatePackage ? (
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={onCreatePackage}
              className="h-6 gap-1 px-2 text-[11px]"
              title={t.ctxNewCustomPackage}
            >
              <PackagePlus className="h-3 w-3" />
              <span>{t.newCustomPkgBtn}</span>
            </Button>
          ) : null}
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={!canUndo}
            onClick={onUndo}
            className="h-6 gap-1 px-2 text-[11px]"
            title={t.ctxUndo}
          >
            <Undo2 className="h-3 w-3" />
            <span>{t.undo}</span>
          </Button>
        </div>
      </div>
    </div>
  )
}
