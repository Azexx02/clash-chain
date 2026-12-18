import {
  BaseEdge,
  EdgeLabelRenderer,
  type EdgeProps,
  getBezierPath,
} from '@xyflow/react'
import { Star, Trash2 } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import type {
  RouteEdgeCategory,
  WorkbenchEdge,
} from '@/features/chain-workbench/layout'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'

function categoryStroke(
  category: RouteEdgeCategory,
  selected: boolean,
): string {
  switch (category) {
    case 'priority':
      return 'var(--warning)'
    case 'custom':
      return selected ? 'var(--ring)' : 'var(--primary)'
    case 'auto':
      return 'var(--success)'
  }
}

function pillClass(category: RouteEdgeCategory, selected: boolean): string {
  switch (category) {
    case 'priority':
      return selected
        ? 'border-warning bg-warning text-warning-foreground'
        : 'border-warning/60 bg-background/95 text-warning-foreground dark:text-warning'
    case 'custom':
      return selected
        ? 'border-primary bg-primary text-primary-foreground'
        : 'border-primary/45 bg-background/95 text-primary'
    case 'auto':
      return 'border-success bg-background/95 text-success'
  }
}

export function RouteEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  markerEnd,
  selected,
  data,
}: EdgeProps<WorkbenchEdge>) {
  const t = useT()
  const [hovered, setHovered] = useState(false)
  const closeTimerRef = useRef<number | null>(null)

  useEffect(
    () => () => {
      if (closeTimerRef.current !== null) {
        window.clearTimeout(closeTimerRef.current)
      }
    },
    [],
  )

  const [edgePath, labelX, labelY] = getBezierPath({
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
  })

  const openPill = () => {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current)
      closeTimerRef.current = null
    }
    setHovered(true)
  }

  const scheduleClose = () => {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current)
    }
    closeTimerRef.current = window.setTimeout(() => {
      setHovered(false)
      closeTimerRef.current = null
    }, 120)
  }

  const variant = data?.variant ?? 'auto'
  const category: RouteEdgeCategory =
    data?.category ?? (variant === 'manual' ? 'custom' : 'auto')
  const isManual = variant === 'manual'
  const isPriority = category === 'priority'
  const isActive = Boolean(data?.isActiveRoute)
  const stroke = categoryStroke(category, Boolean(selected))

  const style = isActive
    ? {
        stroke,
        strokeWidth: selected ? 3.25 : 2.5,
        strokeDasharray: '7 5',
      }
    : {
        stroke,
        strokeWidth: selected ? 3 : isManual ? 2.25 : 1.75,
      }

  const edgeIds = data?.edgeIds ?? []
  const canDelete = Boolean(
    data?.deletable && edgeIds.length > 0 && data?.onDelete,
  )
  const canTogglePrio = Boolean(
    isManual && edgeIds.length > 0 && data?.onTogglePriority,
  )
  const showPill = hovered || Boolean(selected)

  return (
    <>
      <BaseEdge
        id={id}
        path={edgePath}
        markerEnd={markerEnd}
        style={style}
        className={cn(isActive && 'animate-route-flow')}
      />
      <path
        d={edgePath}
        fill="none"
        stroke="transparent"
        strokeWidth={24}
        className="react-flow__edge-interaction cursor-pointer"
        onMouseEnter={openPill}
        onMouseLeave={scheduleClose}
      />
      <EdgeLabelRenderer>
        <div
          data-ctx={isManual ? 'edge' : undefined}
          data-edge-ids={isManual ? edgeIds.join(',') : undefined}
          data-owner-exit-id={isManual ? (data?.ownerExitId ?? '') : undefined}
          onMouseEnter={openPill}
          onMouseLeave={scheduleClose}
          style={{
            transform: `translate(-50%, -50%) translate(${labelX}px,${labelY}px)`,
          }}
          className={cn(
            'nodrag nopan group absolute z-[1000] flex items-center gap-1 whitespace-nowrap rounded-full border px-2 py-0.5 text-[10px] font-medium shadow-xs transition-all duration-150',
            pillClass(category, Boolean(selected)),
            showPill
              ? 'pointer-events-auto scale-100 opacity-100'
              : 'pointer-events-none scale-95 opacity-0',
          )}
        >
          <span>{data?.label ?? t.edgeAuto}</span>
          {canTogglePrio ? (
            <button
              type="button"
              onClick={(event) => {
                event.stopPropagation()
                data?.onTogglePriority?.(
                  edgeIds,
                  data?.priority === 'priority' ? 'backup' : 'priority',
                  data?.ownerExitId,
                )
              }}
              className="rounded p-0.5 transition-colors hover:bg-accent"
              title={t.ctxTogglePriority}
            >
              <Star
                className={cn(
                  'h-3 w-3',
                  isPriority
                    ? 'fill-warning text-warning'
                    : 'text-muted-foreground',
                )}
              />
            </button>
          ) : null}
          {canDelete ? (
            <button
              type="button"
              onClick={(event) => {
                event.stopPropagation()
                data?.onDelete?.(edgeIds, data?.ownerExitId)
              }}
              className={cn(
                'ml-0.5 rounded p-0.5 transition-colors',
                selected
                  ? 'hover:bg-primary-foreground/20'
                  : 'text-muted-foreground hover:text-destructive',
              )}
              title={
                edgeIds.length > 1
                  ? `${t.deleteEdgeMultiPrefix}${edgeIds.length}${t.deleteEdgeMultiSuffix}`
                  : t.deleteEdgeSingleTip
              }
            >
              <Trash2 className="h-3 w-3" />
            </button>
          ) : null}
        </div>
      </EdgeLabelRenderer>
    </>
  )
}
