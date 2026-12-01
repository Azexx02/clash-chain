import type { DropZone } from '@/features/chain-workbench/dnd'
import { cn } from '@/lib/utils'

export function DropZoneOverlay({
  dragZone,
  hasExits,
  splitMode,
}: {
  dragZone: DropZone | null
  hasExits: boolean
  splitMode: boolean
}) {
  if (dragZone === null) {
    return null
  }
  return (
    <div className="pointer-events-none absolute inset-0 z-10 grid grid-cols-12 gap-2 bg-background/40 p-3">
      {!hasExits ? (
        <div className="col-span-12 flex items-center justify-center rounded-lg border-2 border-dashed border-primary bg-primary/10 text-xs font-medium text-primary">
          松开以创建首个固定出口（仅物理节点）
        </div>
      ) : splitMode ? (
        <>
          <div
            className={cn(
              'col-span-5 flex items-end justify-center rounded-lg border-2 border-dashed p-3 text-xs font-medium',
              dragZone === 'relay1'
                ? 'border-primary bg-primary/10 text-primary'
                : 'border-border/50 text-muted-foreground',
            )}
          >
            1级中继区
          </div>
          <div
            className={cn(
              'col-span-3 flex items-end justify-center rounded-lg border-2 border-dashed p-3 text-xs font-medium',
              dragZone === 'relay2'
                ? 'border-primary bg-primary/10 text-primary'
                : 'border-border/50 text-muted-foreground',
            )}
          >
            2级中继区
          </div>
          <div
            className={cn(
              'col-span-4 flex items-end justify-center rounded-lg border-2 border-dashed p-3 text-xs font-medium',
              dragZone === 'exit'
                ? 'border-primary bg-primary/10 text-primary'
                : 'border-border/50 text-muted-foreground',
            )}
          >
            固定出口区
          </div>
        </>
      ) : (
        <>
          <div
            className={cn(
              'col-span-7 flex items-end justify-center rounded-lg border-2 border-dashed p-3 text-xs font-medium',
              dragZone === 'relay1'
                ? 'border-primary bg-primary/10 text-primary'
                : 'border-border/50 text-muted-foreground',
            )}
          >
            中继池区域
          </div>
          <div
            className={cn(
              'col-span-5 flex items-end justify-center rounded-lg border-2 border-dashed p-3 text-xs font-medium',
              dragZone === 'exit'
                ? 'border-primary bg-primary/10 text-primary'
                : 'border-border/50 text-muted-foreground',
            )}
          >
            固定出口区
          </div>
        </>
      )}
    </div>
  )
}
