import { MarkerType } from '@xyflow/react'

import type {
  ChainExit,
  CustomProxyGroup,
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
  LOCAL_DIRECT_NODE_ID,
  exitCanvasNodeId,
  resolveEndpointNodeId,
  resolveVisualHandles,
} from '@/features/chain-workbench/swimlaneItems'
import { type MessageMap, getT } from '@/locales/messages'

export interface EdgeBuildCallbacks {
  onDeleteEdge?: (edgeIds: string[], ownerExitId?: string) => void
  onTogglePriority?: (
    edgeIds: string[],
    nextPriority: ManualEdgePriority,
    ownerExitId?: string,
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
  customGroups: CustomProxyGroup[] = [],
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
    customGroups,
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
    ownerExitId?: string
    edgeIds: string[]
    hasPriority: boolean
    hasCollapsedChild: boolean
  }
  const grouped = new Map<string, VisualGroup>()

  for (const exit of boardExits) {
    for (const edge of exit.manualRoute.edges) {
      const source = resolveEndpointNodeId(
        edge.from,
        exit,
        relayPool,
        subscriptions,
        expandedCapsules,
        true,
        workspaceExcluded,
        customGroups,
      )
      const target = resolveEndpointNodeId(
        edge.to,
        exit,
        relayPool,
        subscriptions,
        expandedCapsules,
        true,
        workspaceExcluded,
        customGroups,
      )
      if (!source || !target || source === target) continue
      const { sourceHandle, targetHandle } = resolveVisualHandles(
        source,
        target,
        edge.sourceHandle,
        edge.targetHandle,
        relayPool,
      )
      const viaCollapsed =
        isCollapsedPackageEndpoint(
          edge.from,
          relayPool,
          exit,
          subscriptions,
          expandedCapsules,
          workspaceExcluded,
          customGroups,
        ) ||
        isCollapsedPackageEndpoint(
          edge.to,
          relayPool,
          exit,
          subscriptions,
          expandedCapsules,
          workspaceExcluded,
          customGroups,
        )
      const isPrio = edge.priority === 'priority'
      const isToExit = edge.to.kind === 'exit'
      const ownerExitId = isToExit ? exit.id : undefined
      const groupKey = isToExit
        ? `exit:${exit.id}|${source}|${sourceHandle}|${target}|${targetHandle}`
        : `shared|${source}|${sourceHandle}|${target}|${targetHandle}`
      const existing = grouped.get(groupKey)
      if (existing) {
        if (!existing.edgeIds.includes(edge.id)) {
          existing.edgeIds.push(edge.id)
        }
        existing.hasPriority = existing.hasPriority || isPrio
        existing.hasCollapsedChild = existing.hasCollapsedChild || viaCollapsed
      } else {
        grouped.set(groupKey, {
          source,
          target,
          sourceHandle,
          targetHandle,
          ownerExitId,
          edgeIds: [edge.id],
          hasPriority: isPrio,
          hasCollapsedChild: viaCollapsed,
        })
      }
    }
  }

  for (const [groupKey, group] of grouped) {
    const pairKey = `${group.source}->${group.target}`
    if (!group.ownerExitId || group.ownerExitId === selectedExit.id) {
      manualPairSet.add(pairKey)
    }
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
        ownerExitId: group.ownerExitId,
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
        customGroups,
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
