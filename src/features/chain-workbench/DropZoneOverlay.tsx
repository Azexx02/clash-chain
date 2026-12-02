import { ViewportPortal } from '@xyflow/react'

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
