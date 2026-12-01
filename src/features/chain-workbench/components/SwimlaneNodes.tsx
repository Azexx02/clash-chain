import { Handle, type Node, type NodeProps, Position } from '@xyflow/react'
import {
  FolderTree,
  Laptop,
  Lock,
  Package,
  Server,
  SlidersHorizontal,
  X,
} from 'lucide-react'
import { memo } from 'react'

import type { ExitRuntimeState, NodeRef } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import type {
  ExitNodeData,
  LocalDirectNodeData,
  RelayNodeData,
} from '@/features/chain-workbench/layout'
import { cn } from '@/lib/utils'
import { useExitTelemetry, useNodeDelay } from '@/stores/telemetryStore'

export const LocalDirectNode = memo(function LocalDirectNode({
  selected: _selected,
}: NodeProps<Node<LocalDirectNodeData, 'localDirect'>>) {
  return (
    <div className="w-60 rounded-lg border border-dashed border-primary/50 bg-card px-3 py-2.5 shadow-xs">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Laptop className="h-4 w-4 text-primary" />
          <span className="text-xs font-semibold text-foreground">
            本机直连入口 (0跳)
          </span>
        </div>
        <Badge variant="outline">Direct</Badge>
      </div>
      <p className="mt-1 text-[11px] text-muted-foreground">
        拖线至右侧出口，声明手动 0 跳直连
      </p>
      <Handle
        type="source"
        position={Position.Right}
        className="!h-2.5 !w-2.5 !border-background !bg-primary"
      />
    </div>
  )
})

function RelayKindIcon({ kind }: { kind: RelayNodeData['sourceKind'] }) {
  if (kind === 'subscription') {
    return <Package className="h-3.5 w-3.5 shrink-0 text-primary" />
  }
  if (kind === 'group') {
    return <FolderTree className="h-3.5 w-3.5 shrink-0 text-primary" />
  }
  return <Server className="h-3.5 w-3.5 shrink-0 text-foreground" />
}

function PhysicalDelayBadge({ nodeRef }: { nodeRef: NodeRef }) {
  const delay = useNodeDelay(nodeRef.sourceId, nodeRef.fingerprint)
  if (delay === undefined) {
    return null
  }
  if (delay === null) {
    return (
      <Badge variant="destructive" className="shrink-0 font-mono text-[10px]">
        超时
      </Badge>
    )
  }
  const variant =
    delay < 150 ? 'success' : delay < 350 ? 'warning' : 'destructive'
  return (
    <Badge variant={variant} className="shrink-0 font-mono text-[10px]">
      {delay}ms
    </Badge>
  )
}

export const RelayCapsuleNode = memo(function RelayCapsuleNode({
  data,
}: NodeProps<Node<RelayNodeData, 'relayNode'>>) {
  const isPhysical = data.sourceKind === 'node'
  const totalCount = data.memberCount ?? 0
  const excludedCount = data.excludedCount ?? 0
  const activeCount = Math.max(0, totalCount - excludedCount)

  return (
    <div
      className={cn(
        'w-60 rounded-lg border bg-card px-3 py-2 shadow-xs',
        isPhysical ? 'border-border' : 'border-primary/40 bg-primary/5',
      )}
    >
      {data.tier === 2 && isPhysical && (
        <Handle
          type="target"
          position={Position.Left}
          className="!h-2.5 !w-2.5 !border-background !bg-primary"
        />
      )}
      <div className="flex items-start justify-between gap-1.5">
        <div className="flex min-w-0 items-center gap-1.5">
          <RelayKindIcon kind={data.sourceKind} />
          <span className="truncate text-xs font-medium text-foreground">
            {data.label}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {isPhysical && data.nodeRef && (
            <PhysicalDelayBadge nodeRef={data.nodeRef} />
          )}
          {!isPhysical && data.memberCount !== undefined && (
            <Badge variant="outline" className="text-[10px]">
              {excludedCount > 0 ? `${activeCount}/${totalCount}` : totalCount}
            </Badge>
          )}
          {!isPhysical && data.onEditExclude && (
            <button
              type="button"
              className="nodrag rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground"
              onClick={() => data.onEditExclude?.(data.tier, data.sourceKey)}
              title="管理排除节点"
            >
              <SlidersHorizontal className="h-3.5 w-3.5" />
            </button>
          )}
          {data.removable && data.onRemove && (
            <button
              type="button"
              className="nodrag rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-destructive"
              onClick={() => data.onRemove?.(data.tier, data.sourceKey)}
              title="从中继池移除"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>
      <p className="mt-1 truncate text-[11px] text-muted-foreground">
        {data.subtitle}
      </p>
      {isPhysical && (
        <Handle
          type="source"
          position={Position.Right}
          className="!h-2.5 !w-2.5 !border-background !bg-primary"
        />
      )}
    </div>
  )
})

function stateSummary(state: ExitRuntimeState | undefined): {
  label: string
  variant: 'success' | 'warning' | 'destructive' | 'secondary' | 'default'
} {
  if (!state) {
    return { label: '待同步', variant: 'secondary' }
  }
  switch (state.kind) {
    case 'dormant':
      return { label: '休眠', variant: 'secondary' }
    case 'coldStart':
      return { label: '冷启动', variant: 'default' }
    case 'autoSteady':
      return { label: '自动稳态', variant: 'success' }
    case 'manualRunning':
      return state.degraded
        ? { label: '备选接管', variant: 'warning' }
        : { label: '手动主路', variant: 'success' }
    case 'paused':
      return { label: '已暂停', variant: 'secondary' }
    case 'rebuilding':
      return { label: '重建中', variant: 'default' }
    case 'degradedGuard':
      return { label: 'Guard 降级', variant: 'warning' }
    case 'frozen':
      return { label: '故障冻结', variant: 'destructive' }
  }
}

export const ExitSwimlaneNode = memo(function ExitSwimlaneNode({
  data,
}: NodeProps<Node<ExitNodeData, 'exitNode'>>) {
  const telemetry = useExitTelemetry(data.exitId)
  const badge = stateSummary(telemetry?.state)
  const ipText =
    telemetry?.observedExitIp ?? telemetry?.baselineExitIp ?? '未验出'
  const rttText =
    telemetry?.lastRttMs != null ? `${telemetry.lastRttMs} ms` : '—'
  const tpText =
    telemetry?.lastThroughputKbps != null
      ? telemetry.lastThroughputKbps >= 1024
        ? `${(telemetry.lastThroughputKbps / 1024).toFixed(1)} Mbps`
        : `${telemetry.lastThroughputKbps} Kbps`
      : null

  return (
    <div
      role="button"
      tabIndex={0}
      className={cn(
        'nodrag w-64 cursor-pointer rounded-lg border bg-card px-3.5 py-3 text-left transition-colors',
        data.selected
          ? 'border-primary ring-2 ring-primary/30'
          : 'border-border hover:border-primary/50',
      )}
      onClick={() => data.onSelect?.(data.exitId)}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          data.onSelect?.(data.exitId)
        }
      }}
    >
      <Handle
        type="target"
        position={Position.Left}
        className="!h-2.5 !w-2.5 !border-background !bg-primary"
      />
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <Lock className="h-3.5 w-3.5 shrink-0 text-primary" />
          <span className="truncate text-xs font-semibold text-foreground">
            {data.displayName}
          </span>
        </div>
        <Badge variant={badge.variant}>{badge.label}</Badge>
      </div>
      <div className="mt-1.5 flex items-center justify-between text-[11px] text-muted-foreground">
        <span className="truncate">{data.entryDomain || '直连落地'}</span>
        <span className="font-mono">{ipText}</span>
      </div>
      <div className="mt-1 flex items-center justify-between text-[11px] text-muted-foreground">
        <span>{data.hasManual ? '手动编排模式' : '全自动优选'}</span>
        <span className="font-mono">
          {tpText ? `${rttText} · ${tpText}` : rttText}
        </span>
      </div>
    </div>
  )
})
