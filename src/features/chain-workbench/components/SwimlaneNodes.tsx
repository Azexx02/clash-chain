import type { NodeProps } from '@xyflow/react'
import {
  ChevronDown,
  ChevronRight,
  Laptop,
  Lock,
  Package,
  Pause,
  Server,
  X,
} from 'lucide-react'
import { memo, useMemo } from 'react'

import { Badge } from '@/components/ui/badge'
import {
  NodeFourWayHandles,
  PackageChildHandles,
} from '@/features/chain-workbench/components/ProximityHandles'
import {
  type ExitNodeData,
  type LocalDirectNodeData,
  type PackageGroupNodeData,
  type PackageMemberNodeData,
  type RelayNodeData,
  SWIMLANE_CHILD_HEIGHT,
  SWIMLANE_COL_WIDTH,
  SWIMLANE_EXIT_WIDTH,
  SWIMLANE_NODE_HEIGHT,
} from '@/features/chain-workbench/layout'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useExitTelemetry, useNodeDelay } from '@/stores/telemetryStore'

export const PackageGroupBackdropNode = memo(function PackageGroupBackdropNode({
  data,
}: NodeProps & { data: PackageGroupNodeData }) {
  return (
    <div
      style={{ width: data.width, height: data.height }}
      className="pointer-events-none rounded-xl border border-primary/35 bg-primary/[0.04]"
    />
  )
})

export const LocalDirectNode = memo(function LocalDirectNode({
  id,
  data,
  positionAbsoluteX,
  positionAbsoluteY,
  width,
  height,
}: NodeProps & { data: LocalDirectNodeData }) {
  const t = useT()
  const connected = useMemo(
    () => new Set(data.connectedHandles),
    [data.connectedHandles],
  )
  return (
    <div
      onDragStart={(e) => e.preventDefault()}
      className="relative w-60 select-none rounded-lg border border-dashed border-border bg-background/95 px-3 py-2.5 shadow-xs"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-xs font-medium text-foreground">
          <Laptop className="h-3.5 w-3.5 text-primary" />
          <span>{t.localDirectTitle}</span>
        </div>
        <Badge variant="outline" className="text-[10px]">
          {t.localDirectBadge}
        </Badge>
      </div>
      <p className="mt-1 text-[11px] text-muted-foreground">
        {t.localDirectHint}
      </p>
      <NodeFourWayHandles
        nodeId={id}
        absX={positionAbsoluteX}
        absY={positionAbsoluteY}
        width={width ?? SWIMLANE_COL_WIDTH}
        height={height ?? SWIMLANE_NODE_HEIGHT}
        showLeft={false}
        showRight={true}
        allowIncoming={false}
        allowOutgoing={true}
        connectedHandles={connected}
      />
    </div>
  )
})

function renderDelayBadge(delayMs: number | null) {
  if (delayMs === null) return null
  const tone =
    delayMs < 150
      ? 'text-success'
      : delayMs < 350
        ? 'text-warning'
        : 'text-destructive'
  return (
    <span className={cn('shrink-0 font-mono text-[10px] tabular-nums', tone)}>
      {delayMs}ms
    </span>
  )
}

export const RelayCapsuleNode = memo(function RelayCapsuleNode({
  id,
  data,
  positionAbsoluteX,
  positionAbsoluteY,
  width,
  height,
}: NodeProps & { data: RelayNodeData }) {
  const t = useT()
  const isNode = data.sourceKind === 'node'
  const delayMs = useNodeDelay(
    data.nodeRef?.sourceId ?? '',
    data.nodeRef?.fingerprint ?? '',
  )
  const connected = useMemo(
    () => new Set(data.connectedHandles),
    [data.connectedHandles],
  )

  return (
    <div
      data-ctx="relay"
      data-expand-key={isNode ? '' : data.expandKey}
      data-tier={String(data.tier)}
      data-source-key={data.sourceKey}
      data-source-kind={data.sourceKind}
      data-can-edit-pkg={data.sourceKind === 'customPackage' ? 'true' : ''}
      onDragStart={(e) => e.preventDefault()}
      className={cn(
        'relative w-60 select-none rounded-lg border px-3 py-2.5 shadow-xs transition-colors',
        data.draggable && 'cursor-grab active:cursor-grabbing',
        isNode
          ? 'border-border bg-card'
          : 'border-primary/40 bg-card hover:border-primary/70',
      )}
    >
      <div className="flex items-start justify-between gap-1.5">
        <div className="flex min-w-0 items-center gap-1.5">
          {!isNode && data.onToggleExpand ? (
            <button
              type="button"
              onClick={() => data.onToggleExpand?.(data.expandKey)}
              className="nodrag rounded p-0.5 text-primary hover:bg-primary/15"
              title={data.expanded ? t.collapsePkgTip : t.expandPkgTip}
            >
              {data.expanded ? (
                <ChevronDown className="h-3.5 w-3.5 shrink-0" />
              ) : (
                <ChevronRight className="h-3.5 w-3.5 shrink-0" />
              )}
            </button>
          ) : isNode ? (
            <Server className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
          ) : (
            <Package className="h-3.5 w-3.5 shrink-0 text-primary" />
          )}
          <span className="truncate text-xs font-medium text-foreground">
            {data.label}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          {isNode && data.nodeRef ? renderDelayBadge(delayMs ?? null) : null}
          {!isNode && data.memberCount !== undefined ? (
            <Badge variant="secondary" className="h-4 px-1.5 text-[10px]">
              {data.memberCount}
            </Badge>
          ) : null}
          {data.removable && data.onRemove ? (
            <button
              type="button"
              onClick={() => data.onRemove?.(data.tier, data.sourceKey)}
              className="nodrag rounded p-0.5 text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
              title={t.removeFromPoolTip}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          ) : null}
        </div>
      </div>

      <p className="mt-1 truncate text-[11px] text-muted-foreground">
        {data.subtitle}
      </p>

      <NodeFourWayHandles
        nodeId={id}
        absX={positionAbsoluteX}
        absY={positionAbsoluteY}
        width={width ?? SWIMLANE_COL_WIDTH}
        height={height ?? SWIMLANE_NODE_HEIGHT}
        showLeft={true}
        showRight={true}
        allowIncoming={true}
        allowOutgoing={true}
        connectedHandles={connected}
      />
    </div>
  )
})

export const PackageMemberNode = memo(function PackageMemberNode({
  id,
  data,
  positionAbsoluteX,
  positionAbsoluteY,
  height,
}: NodeProps & { data: PackageMemberNodeData }) {
  const t = useT()
  const delayMs = useNodeDelay(data.nodeRef.sourceId, data.nodeRef.fingerprint)
  const connected = useMemo(
    () => new Set(data.connectedHandles),
    [data.connectedHandles],
  )

  return (
    <div
      onDragStart={(e) => e.preventDefault()}
      className="relative w-[216px] select-none rounded-md border border-border/80 border-l-2 border-l-primary/70 bg-background/95 px-2.5 py-1.5 shadow-2xs"
    >
      <div className="flex items-center justify-between gap-1.5">
        <span className="truncate text-[11px] font-medium text-foreground">
          {data.label}
        </span>
        <div className="flex shrink-0 items-center gap-1">
          {renderDelayBadge(delayMs ?? null)}
          {data.onRemoveMember ? (
            <button
              type="button"
              onClick={() =>
                data.onRemoveMember?.(
                  data.tier,
                  data.packageKey,
                  data.nodeRef.fingerprint,
                )
              }
              className="nodrag rounded p-0.5 text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
              title={t.removePkgMemberTip}
            >
              <X className="h-3 w-3" />
            </button>
          ) : null}
        </div>
      </div>
      <p className="truncate text-[10px] text-muted-foreground">
        {data.subtitle}
      </p>
      <PackageChildHandles
        nodeId={id}
        packageKey={data.packageKey}
        absX={positionAbsoluteX}
        absY={positionAbsoluteY}
        height={height ?? SWIMLANE_CHILD_HEIGHT}
        connectedHandles={connected}
      />
    </div>
  )
})

export const ExitSwimlaneNode = memo(function ExitSwimlaneNode({
  id,
  data,
  positionAbsoluteX,
  positionAbsoluteY,
  width,
  height,
}: NodeProps & { data: ExitNodeData }) {
  const t = useT()
  const telemetry = useExitTelemetry(data.exitId)
  const connected = useMemo(
    () => new Set(data.connectedHandles),
    [data.connectedHandles],
  )
  const statusText = !data.hasManual
    ? t.exitStatusAuto
    : data.hasAnchoredStart
      ? t.exitStatusManualAnchored
      : t.exitStatusSegmentBound

  return (
    <div
      onClick={() => data.onSelect?.(data.exitId)}
      onDragStart={(e) => e.preventDefault()}
      className={cn(
        'relative w-64 cursor-pointer select-none rounded-lg border px-3 py-2.5 shadow-xs transition-all',
        data.selected
          ? 'border-primary bg-primary/5 ring-1 ring-primary/40'
          : 'border-border bg-card hover:border-primary/40',
        data.paused && 'opacity-65',
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <Lock className="h-3.5 w-3.5 shrink-0 text-primary" />
          <span className="truncate text-xs font-semibold text-foreground">
            {data.displayName}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {renderDelayBadge(telemetry?.lastRttMs ?? null)}
          {data.paused ? (
            <Badge variant="secondary" className="gap-1 text-[10px]">
              <Pause className="h-2.5 w-2.5" />
              {t.pausedBadge}
            </Badge>
          ) : null}
        </div>
      </div>

      <p className="mt-1 truncate font-mono text-[11px] text-muted-foreground">
        {data.entryDomain}
      </p>
      <p className="mt-1 text-[11px] text-muted-foreground">{statusText}</p>

      <NodeFourWayHandles
        nodeId={id}
        absX={positionAbsoluteX}
        absY={positionAbsoluteY}
        width={width ?? SWIMLANE_EXIT_WIDTH}
        height={height ?? SWIMLANE_NODE_HEIGHT}
        showLeft={true}
        showRight={false}
        allowIncoming={true}
        allowOutgoing={false}
        connectedHandles={connected}
      />
    </div>
  )
})
