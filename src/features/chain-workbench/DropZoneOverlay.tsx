import { ViewportPortal } from '@xyflow/react'
import { Lock } from 'lucide-react'

import type { ChainExit, RelayPoolConfig } from '@/api/chain'
import {
  type DropZone,
  computeSwimlaneBounds,
} from '@/features/chain-workbench/dnd'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'

interface DropZoneOverlayProps {
  dragZone: DropZone | null
  boardExits: ChainExit[]
  relayPool: RelayPoolConfig
  minHeight?: number
}

export function DropZoneOverlay({
  dragZone,
  boardExits,
  relayPool,
  minHeight = 180,
}: DropZoneOverlayProps) {
  const t = useT()
  const columns = computeSwimlaneBounds(boardExits, relayPool, minHeight, t)

  return (
    <ViewportPortal>
      <div className="pointer-events-none">
        {columns.map((col) => {
          const active = dragZone !== null && col.key === dragZone
          return (
            <div
              key={col.key}
              style={{
                transform: `translate(${col.x}px, ${col.y}px)`,
                width: col.width,
                height: col.height,
              }}
              className={cn(
                'absolute top-0 left-0 flex items-end justify-center rounded-xl border border-dashed pb-2 transition-colors',
                active
                  ? 'border-primary bg-primary/10 text-primary'
                  : 'border-border/60 bg-muted/20 text-muted-foreground/70',
              )}
            >
              <span className="text-[11px] font-medium">{col.title}</span>
            </div>
          )
        })}
      </div>
    </ViewportPortal>
  )
}

export function BoardEmptyState({
  boardName,
  dragging,
}: {
  boardName: string
  dragging: boolean
}) {
  const t = useT()
  return (
    <>
      {dragging ? (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center bg-background/40 p-4">
          <div className="flex h-full w-full items-center justify-center rounded-lg border-2 border-dashed border-primary bg-primary/10 text-xs font-medium text-primary">
            {t.dropEmptyHintPrefix}
            {boardName}
            {t.dropEmptyHintSuffix}
          </div>
        </div>
      ) : null}
      <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center">
        <Lock className="h-8 w-8 text-muted-foreground" />
        <p className="text-sm font-medium text-foreground">
          {t.boardEmptyTitlePrefix}
          {boardName}
          {t.boardEmptyTitleSuffix}
        </p>
        <p className="max-w-sm text-xs text-muted-foreground">
          {t.boardEmptyDesc}
        </p>
      </div>
    </>
  )
}
