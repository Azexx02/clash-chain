import { MarkerType } from '@xyflow/react'

import type {
  ChainExit,
  ExitTelemetry,
  ManualEdgePriority,
  RelayPoolConfig,
  SubscriptionSummary,
} from '@/api/chain'
import {
  isCollapsedPackageEndpoint,
  resolveActiveChainIds,
  resolveActiveSegmentCategory,
} from '@/features/chain-workbench/activeChain'
import type {
  RouteEdgeCategory,
  WorkbenchEdge,
} from '@/features/chain-workbench/layout'
import {
  exitCanvasNodeId,
  LOCAL_DIRECT_NODE_ID,
  resolveEndpointNodeId,
} from '@/features/chain-workbench/swimlaneItems'
import { type MessageMap, getT } from '@/locales/messages'

export interface EdgeBuildCallbacks {
  onDeleteEdge?: (edgeIds: string[]) => void
  onTogglePriority?: (
    edgeIds: string[],
    nextPriority: ManualEdgePriority,
  ) => void
}

function categoryStrokeColor(category: RouteEdgeCategory): string {
  switch (category) {
    case 'priority':
      return 'var(--warning)'
    case 'custom':
      return 'var(--primary)'
    case 'auto':
      return 'var(--success)'
  }
}

export function buildWorkbenchEdges(
  boardExits: ChainExit[],
  selectedExitId: string | null,
  relayPool: RelayPoolConfig,
  telemetry: ExitTelemetry | null,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  callbacks: EdgeBuildCallbacks = {},
  workspaceExcluded?: ReadonlySet<string>,
  t: MessageMap = getT(),
): WorkbenchEdge[] {
  const selectedExit =
    boardExits.find((e) => e.id === selectedExitId) ?? boardExits[0] ?? null
  if (!selectedExit) return []

  const exitIdStr = exitCanvasNodeId(selectedExit.id)
  const edges: WorkbenchEdge[] = []
  const manualPairSet = new Set<string>()
  const activeChain = resolveActiveChainIds(
    selectedExit,
    relayPool,
    telemetry,
    subscriptions,
    expandedCapsules,
    workspaceExcluded,
  )
  const activePairSet = new Set<string>()
  if (activeChain) {
    for (let i = 0; i < activeChain.length - 1; i += 1) {
      const u = activeChain[i]
      const v = activeChain[i + 1]
      if (u && v && u !== v) activePairSet.add(`${u}->${v}`)
    }
  }

  interface VisualGroup {
    source: string
    target: string
    sourceHandle: string
    targetHandle: string
    edgeIds: string[]
    hasPriority: boolean
    hasCollapsedChild: boolean
  }
  const grouped = new Map<string, VisualGroup>()

  for (const edge of selectedExit.manualRoute.edges) {
    const source = resolveEndpointNodeId(
      edge.from,
      selectedExit,
      relayPool,
      subscriptions,
      expandedCapsules,
      true,
      workspaceExcluded,
    )
    const target = resolveEndpointNodeId(
      edge.to,
      selectedExit,
      relayPool,
      subscriptions,
      expandedCapsules,
      true,
      workspaceExcluded,
    )
    if (!source || !target || source === target) continue
    const sourceHandle = edge.sourceHandle ?? 'right'
    const targetHandle = edge.targetHandle ?? 'left'
    const viaCollapsed =
      isCollapsedPackageEndpoint(
        edge.from,
        relayPool,
        selectedExit,
        subscriptions,
        expandedCapsules,
        workspaceExcluded,
      ) ||
      isCollapsedPackageEndpoint(
        edge.to,
        relayPool,
        selectedExit,
        subscriptions,
        expandedCapsules,
        workspaceExcluded,
      )
    const isPrio = edge.priority === 'priority'
    const groupKey = `${source}|${sourceHandle}|${target}|${targetHandle}`
    const existing = grouped.get(groupKey)
    if (existing) {
      existing.edgeIds.push(edge.id)
      existing.hasPriority = existing.hasPriority || isPrio
      existing.hasCollapsedChild = existing.hasCollapsedChild || viaCollapsed
    } else {
      grouped.set(groupKey, {
        source,
        target,
        sourceHandle,
        targetHandle,
        edgeIds: [edge.id],
        hasPriority: isPrio,
        hasCollapsedChild: viaCollapsed,
      })
    }
  }

  for (const [groupKey, group] of grouped) {
    const pairKey = `${group.source}->${group.target}`
    manualPairSet.add(pairKey)
    const count = group.edgeIds.length
    const priority: ManualEdgePriority = group.hasPriority
      ? 'priority'
      : 'backup'
    const category: RouteEdgeCategory =
      priority === 'priority' ? 'priority' : 'custom'
    const label = !group.hasCollapsedChild
      ? priority === 'priority'
        ? `★ ${t.edgePriority}`
        : t.edgeCustom
      : priority === 'priority'
        ? `${t.edgePriorityPkgPrefix}${count}${t.edgePkgCountSuffix}`
        : `${t.edgeCustomPkgPrefix}${count}${t.edgePkgCountSuffix}`
    edges.push({
      id:
        count === 1
          ? `manual:${group.edgeIds[0]}`
          : `manual-bundle:${groupKey}`,
      source: group.source,
      target: group.target,
      sourceHandle: group.sourceHandle,
      targetHandle: group.targetHandle,
      type: 'routeEdge',
      selectable: true,
      markerEnd: {
        type: MarkerType.ArrowClosed,
        width: 15,
        height: 15,
        color: categoryStrokeColor(category),
      },
      data: {
        variant: 'manual',
        category,
        priority,
        isActiveRoute: activePairSet.has(pairKey),
        edgeIds: group.edgeIds,
        label,
        deletable: true,
        onDelete: callbacks.onDeleteEdge,
        onTogglePriority: callbacks.onTogglePriority,
      },
    })
  }

  if (selectedExit.paused) return edges

  if (activeChain) {
    const latencySuffix =
      telemetry?.lastRttMs != null
        ? ` · ${Math.round(telemetry.lastRttMs)}ms`
        : ''
    for (let idx = 0; idx < activeChain.length - 1; idx += 1) {
      const src = activeChain[idx]
      const dst = activeChain[idx + 1]
      if (!src || !dst || src === dst || manualPairSet.has(`${src}->${dst}`)) {
        continue
      }
      const segCategory = resolveActiveSegmentCategory(
        src,
        dst,
        selectedExit,
        relayPool,
        subscriptions,
        expandedCapsules,
        workspaceExcluded,
      )
      const baseLabel =
        segCategory === 'priority'
          ? `★ ${t.edgePriority}`
          : segCategory === 'custom'
            ? t.edgeCustom
            : t.edgeAuto
      const strokeColor = categoryStrokeColor(segCategory)
      edges.push({
        id: `auto:${selectedExit.id}:${idx}:${src}->${dst}`,
        source: src,
        target: dst,
        sourceHandle: 'right',
        targetHandle: 'left',
        type: 'routeEdge',
        selectable: false,
        markerEnd: {
          type: MarkerType.ArrowClosed,
          width: 14,
          height: 14,
          color: strokeColor,
        },
        data: {
          variant: 'auto',
          category: segCategory,
          isActiveRoute: true,
          label: idx === 0 ? `${baseLabel}${latencySuffix}` : baseLabel,
          deletable: false,
        },
      })
    }
    return edges
  }

  if (selectedExit.manualRoute.edges.length === 0) {
    edges.push({
      id: `auto:${selectedExit.id}:default`,
      source: LOCAL_DIRECT_NODE_ID,
      target: exitIdStr,
      sourceHandle: 'right',
      targetHandle: 'left',
      type: 'routeEdge',
      selectable: false,
      markerEnd: {
        type: MarkerType.ArrowClosed,
        width: 14,
        height: 14,
        color: categoryStrokeColor('auto'),
      },
      data: {
        variant: 'auto',
        category: 'auto',
        isActiveRoute: false,
        label: t.edgeAutoAll,
        deletable: false,
      },
    })
  }

  return edges
}
