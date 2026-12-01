import type {
  ChainExit,
  ExitTelemetry,
  ManualPathSpec,
  NodeRef,
  RelaySourceItem,
} from '@/api/chain'
import {
  LOCAL_DIRECT_NODE_ID,
  type LayoutCallbacks,
  type WorkbenchEdge,
  exitCanvasNodeId,
  isSameNodeRef,
  relayCanvasNodeId,
} from '@/features/chain-workbench/layout'

function formatEdgeMetrics(tel?: ExitTelemetry): string {
  if (!tel) {
    return ''
  }
  const parts: string[] = []
  if (tel.lastRttMs !== null) {
    parts.push(`${tel.lastRttMs}ms`)
  }
  if (tel.lastThroughputKbps !== null) {
    parts.push(
      tel.lastThroughputKbps >= 1024
        ? `${(tel.lastThroughputKbps / 1024).toFixed(1)} Mbps`
        : `${tel.lastThroughputKbps} Kbps`,
    )
  }
  return parts.join(' · ')
}

function resolveManualHopNodeId(
  exit: ChainExit,
  hop: NodeRef,
  preferredTier: 1 | 2,
): string {
  const item: RelaySourceItem = { kind: 'node', node: hop }
  if (exit.relayPool.tierMode !== 'split2_tier') {
    return relayCanvasNodeId(1, item)
  }
  const t1Has = exit.relayPool.tier1Sources.some(
    (src) => src.kind === 'node' && isSameNodeRef(src.node, hop),
  )
  const t2Has = exit.relayPool.tier2Sources.some(
    (src) => src.kind === 'node' && isSameNodeRef(src.node, hop),
  )
  if (preferredTier === 2 || (t2Has && !t1Has)) {
    return relayCanvasNodeId(2, item)
  }
  return relayCanvasNodeId(1, item)
}

function appendManualSpecEdges(
  out: WorkbenchEdge[],
  exit: ChainExit,
  spec: ManualPathSpec,
  variant: 'primary' | 'backup',
  routeSlot: string,
  labelPrefix: string,
  metricsSuffix: string,
  callbacks: LayoutCallbacks,
): void {
  const exitId = exitCanvasNodeId(exit.id)
  const withMetrics = (base: string) =>
    metricsSuffix ? `${base} · ${metricsSuffix}` : base

  const mkEdge = (
    edgeId: string,
    source: string,
    target: string,
    label: string,
    showActions: boolean,
  ): WorkbenchEdge => ({
    id: edgeId,
    source,
    target,
    type: 'routeEdge',
    data: {
      variant,
      label,
      routeSlot,
      showActions,
      onPromote: callbacks.onPromoteRoute,
      onDelete: callbacks.onDeleteRoute,
    },
  })

  if (spec.hops.length === 0) {
    out.push(
      mkEdge(
        `${routeSlot}:direct`,
        LOCAL_DIRECT_NODE_ID,
        exitId,
        withMetrics(`${labelPrefix} · 0跳直连`),
        true,
      ),
    )
    return
  }
  if (spec.hops.length === 1 && spec.hops[0]) {
    const hopId = resolveManualHopNodeId(exit, spec.hops[0], 1)
    out.push(
      mkEdge(
        `${routeSlot}:h1`,
        hopId,
        exitId,
        withMetrics(`${labelPrefix} · 1跳中继`),
        true,
      ),
    )
    return
  }
  if (spec.hops.length === 2 && spec.hops[0] && spec.hops[1]) {
    const hop1Id = resolveManualHopNodeId(exit, spec.hops[0], 1)
    const hop2Id = resolveManualHopNodeId(
      exit,
      spec.hops[1],
      exit.relayPool.tierMode === 'split2_tier' ? 2 : 1,
    )
    out.push(
      mkEdge(
        `${routeSlot}:h1`,
        hop1Id,
        hop2Id,
        `${labelPrefix} · 第1跳`,
        false,
      ),
    )
    out.push(
      mkEdge(
        `${routeSlot}:h2`,
        hop2Id,
        exitId,
        withMetrics(`${labelPrefix} · 2跳到达`),
        true,
      ),
    )
  }
}

export function buildWorkbenchEdges(
  exits: ChainExit[],
  selectedExitId: string | null,
  telemetryByExit: Record<string, ExitTelemetry>,
  callbacks: LayoutCallbacks = {},
): WorkbenchEdge[] {
  const selectedId = selectedExitId ?? exits[0]?.id ?? null
  const edges: WorkbenchEdge[] = []

  for (const exit of exits) {
    const target = exitCanvasNodeId(exit.id)
    const isSelected = exit.id === selectedId
    const hasManual =
      exit.manualRoute.primary !== null || exit.manualRoute.backups.length > 0
    const tel = telemetryByExit[exit.id]
    const metrics = formatEdgeMetrics(tel)

    if (!hasManual) {
      const hopSummary =
        tel && tel.activeHops.length > 0
          ? `自动 · ${tel.activeHops.join('→')}`
          : '自动最优'
      const label = exit.paused
        ? '已暂停'
        : metrics
          ? `${hopSummary} · ${metrics}`
          : hopSummary
      edges.push({
        id: `auto:${exit.id}`,
        source: LOCAL_DIRECT_NODE_ID,
        target,
        type: 'routeEdge',
        animated: !exit.paused,
        data: {
          variant: 'auto',
          label,
          routeSlot: 'auto',
          showActions: false,
        },
      })
      continue
    }

    if (!isSelected) {
      edges.push({
        id: `summary:${exit.id}`,
        source: LOCAL_DIRECT_NODE_ID,
        target,
        type: 'routeEdge',
        data: {
          variant: 'primary',
          label: metrics ? `手动路由 · ${metrics}` : '手动路由 (点击查看)',
          routeSlot: 'summary',
          showActions: false,
        },
      })
      continue
    }

    if (exit.manualRoute.primary) {
      const primaryActive = tel?.activeOrigin !== 'manual_backup'
      appendManualSpecEdges(
        edges,
        exit,
        exit.manualRoute.primary,
        'primary',
        'primary',
        '主路径',
        primaryActive ? metrics : '',
        callbacks,
      )
    }
    exit.manualRoute.backups.forEach((backup, idx) => {
      appendManualSpecEdges(
        edges,
        exit,
        backup,
        'backup',
        `backup:${idx}`,
        `B${idx + 1}`,
        '',
        callbacks,
      )
    })
  }
  return edges
}
