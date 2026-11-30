import {
  BaseEdge,
  EdgeLabelRenderer,
  type EdgeProps,
  getBezierPath,
} from '@xyflow/react'
import { ArrowUpCircle, Trash2 } from 'lucide-react'
import { memo } from 'react'

import type { WorkbenchEdge } from '@/features/chain-workbench/layout'
import { cn } from '@/lib/utils'

function edgeStroke(variant: 'auto' | 'primary' | 'backup'): {
  stroke: string
  strokeWidth: number
  strokeDasharray?: string
} {
  if (variant === 'primary') {
    return { stroke: 'var(--primary)', strokeWidth: 2.25 }
  }
  if (variant === 'backup') {
    return {
      stroke: 'var(--muted-foreground)',
      strokeWidth: 1.75,
      strokeDasharray: '6 4',
    }
  }
  return { stroke: 'var(--success)', strokeWidth: 2 }
}

export const RouteEdge = memo(function RouteEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  data,
}: EdgeProps<WorkbenchEdge>) {
  const [edgePath, labelX, labelY] = getBezierPath({
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  })

  const variant = data?.variant ?? 'auto'
  const style = edgeStroke(variant)
  const canPromote =
    Boolean(data?.showActions) && data?.routeSlot.startsWith('backup:')
  const canDelete =
    Boolean(data?.showActions) &&
    (data?.routeSlot === 'primary' || data?.routeSlot.startsWith('backup:'))

  return (
    <>
      <BaseEdge id={id} path={edgePath} style={style} />
      {data?.label && (
        <EdgeLabelRenderer>
          <div
            style={{
              transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
            }}
            className={cn(
              'nodrag nopan pointer-events-auto absolute flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-medium shadow-xs',
              variant === 'primary'
                ? 'border-primary/40 bg-card text-primary'
                : variant === 'auto'
                  ? 'border-success/40 bg-card text-success'
                  : 'border-border bg-card text-muted-foreground',
            )}
          >
            <span>{data.label}</span>
            {canPromote && (
              <button
                type="button"
                className="rounded p-0.5 text-primary hover:bg-accent"
                title="升为主路径"
                onClick={() => data.onPromote?.(data.routeSlot)}
              >
                <ArrowUpCircle className="h-3 w-3" />
              </button>
            )}
            {canDelete && (
              <button
                type="button"
                className="rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-destructive"
                title="删除此手工路径"
                onClick={() => data.onDelete?.(data.routeSlot)}
              >
                <Trash2 className="h-3 w-3" />
              </button>
            )}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  )
})
