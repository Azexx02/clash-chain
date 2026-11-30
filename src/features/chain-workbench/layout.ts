import type { Edge, Node } from '@xyflow/react'

import type {
  ChainExit,
  NodeRef,
  RelaySourceItem,
  RelayTierMode,
} from '@/api/chain'

export type LocalDirectNodeData = {
  kind: 'localDirect'
}

export type RelayNodeData = {
  tier: 1 | 2
  sourceKind: RelaySourceItem['kind']
  sourceKey: string
  label: string
  subtitle: string
  removable: boolean
  onRemove?: (tier: 1 | 2, sourceKey: string) => void
}

export type ExitNodeData = {
  exitId: string
  displayName: string
  entryDomain: string
  paused: boolean
  hasManual: boolean
  selected: boolean
  onSelect?: (exitId: string) => void
}

export type WorkbenchNode =
  | Node<LocalDirectNodeData, 'localDirect'>
  | Node<RelayNodeData, 'relayNode'>
  | Node<ExitNodeData, 'exitNode'>

type RouteEdgeData = {
  variant: 'auto' | 'primary' | 'backup'
  label: string
  routeSlot: string
  showActions: boolean
  onPromote?: (routeSlot: string) => void
  onDelete?: (routeSlot: string) => void
}

export type WorkbenchEdge = Edge<RouteEdgeData, 'routeEdge'>

export interface LayoutCallbacks {
  onRemoveRelay?: (tier: 1 | 2, sourceKey: string) => void
  onSelectExit?: (exitId: string) => void
  onPromoteRoute?: (routeSlot: string) => void
  onDeleteRoute?: (routeSlot: string) => void
}

export const LOCAL_DIRECT_NODE_ID = 'local-direct'
export const SWIMLANE_COL_X = {
  tier1: 24,
  tier2: 320,
  exitUnified: 360,
  exitSplit: 640,
} as const

export function isSameNodeRef(a: NodeRef, b: NodeRef): boolean {
  return a.sourceId === b.sourceId && a.fingerprint === b.fingerprint
}

export function relaySourceKey(item: RelaySourceItem): string {
  switch (item.kind) {
    case 'node':
      return `node:${item.node.sourceId}:${item.node.fingerprint}`
    case 'group':
      return `group:${item.source_id}:${item.group_name}`
    case 'subscription':
      return `sub:${item.source_id}`
  }
}

export function relayCanvasNodeId(tier: 1 | 2, item: RelaySourceItem): string {
  return `t${tier}:${relaySourceKey(item)}`
}

export function exitCanvasNodeId(exitId: string): string {
  return `exit:${exitId}`
}

function appendUniqueNode(
  list: RelaySourceItem[],
  seen: Set<string>,
  node: NodeRef,
): void {
  const item: RelaySourceItem = { kind: 'node', node }
  const key = relaySourceKey(item)
  if (!seen.has(key)) {
    seen.add(key)
    list.push(item)
  }
}

function collectSwimlaneRelayItems(
  exit: ChainExit,
  tierMode: RelayTierMode,
): { tier1: RelaySourceItem[]; tier2: RelaySourceItem[] } {
  const tier1 = [...exit.relayPool.tier1Sources]
  const tier2 =
    tierMode === 'split2_tier' ? [...exit.relayPool.tier2Sources] : []
  const t1Keys = new Set(tier1.map(relaySourceKey))
  const t2Keys = new Set(tier2.map(relaySourceKey))
  const specs = [
    ...(exit.manualRoute.primary ? [exit.manualRoute.primary] : []),
    ...exit.manualRoute.backups,
  ]

  for (const spec of specs) {
    if (spec.hops.length === 1 && spec.hops[0]) {
      const hopItem: RelaySourceItem = { kind: 'node', node: spec.hops[0] }
      const inT2Only =
        tierMode === 'split2_tier' &&
        t2Keys.has(relaySourceKey(hopItem)) &&
        !t1Keys.has(relaySourceKey(hopItem))
      if (!inT2Only) {
        appendUniqueNode(tier1, t1Keys, spec.hops[0])
      }
    } else if (spec.hops.length === 2 && spec.hops[0] && spec.hops[1]) {
      appendUniqueNode(tier1, t1Keys, spec.hops[0])
      if (tierMode === 'split2_tier') {
        appendUniqueNode(tier2, t2Keys, spec.hops[1])
      } else {
        appendUniqueNode(tier1, t1Keys, spec.hops[1])
      }
    }
  }
  return { tier1, tier2 }
}

function describeRelaySource(item: RelaySourceItem): {
  label: string
  subtitle: string
} {
  switch (item.kind) {
    case 'node':
      return {
        label: item.node.displayName,
        subtitle: item.node.entryDomain || '物理节点 · 可手动连线',
      }
    case 'group':
      return {
        label: `分组胶囊 · ${item.group_name}`,
        subtitle: '订阅策略组 · 自动优选中继池',
      }
    case 'subscription':
      return {
        label: `整包订阅 · ${item.label}`,
        subtitle: '全量订阅池 · 自动筛选中继',
      }
  }
}

function buildTierNodes(
  items: RelaySourceItem[],
  explicitKeys: Set<string>,
  tier: 1 | 2,
  x: number,
  onRemove?: (tier: 1 | 2, sourceKey: string) => void,
): WorkbenchNode[] {
  return items.map((item, idx) => {
    const key = relaySourceKey(item)
    const meta = describeRelaySource(item)
    return {
      id: relayCanvasNodeId(tier, item),
      type: 'relayNode',
      position: { x, y: 120 + idx * 88 },
      draggable: false,
      data: {
        tier,
        sourceKind: item.kind,
        sourceKey: key,
        label: meta.label,
        subtitle: meta.subtitle,
        removable: explicitKeys.has(key),
        onRemove,
      },
    }
  })
}

function buildExitNodes(
  exits: ChainExit[],
  selectedExitId: string | null,
  exitX: number,
  onSelectExit?: (exitId: string) => void,
): WorkbenchNode[] {
  return exits.map((exit, idx) => ({
    id: exitCanvasNodeId(exit.id),
    type: 'exitNode',
    position: { x: exitX, y: 24 + idx * 124 },
    draggable: false,
    data: {
      exitId: exit.id,
      displayName: exit.displayName,
      entryDomain: exit.exitNode.entryDomain,
      paused: exit.paused,
      hasManual:
        exit.manualRoute.primary !== null ||
        exit.manualRoute.backups.length > 0,
      selected: selectedExitId === exit.id,
      onSelect: onSelectExit,
    },
  }))
}

export function computeSwimlaneLayout(
  exits: ChainExit[],
  selectedExitId: string | null,
  tierModeOverride?: RelayTierMode,
  callbacks: LayoutCallbacks = {},
): WorkbenchNode[] {
  const selectedExit =
    exits.find((e) => e.id === selectedExitId) ?? exits[0] ?? null
  const tierMode =
    tierModeOverride ?? selectedExit?.relayPool.tierMode ?? 'unified'
  const nodes: WorkbenchNode[] = [
    {
      id: LOCAL_DIRECT_NODE_ID,
      type: 'localDirect',
      position: { x: SWIMLANE_COL_X.tier1, y: 24 },
      draggable: false,
      data: { kind: 'localDirect' },
    },
  ]

  if (selectedExit) {
    const { tier1, tier2 } = collectSwimlaneRelayItems(selectedExit, tierMode)
    const t1Explicit = new Set(
      selectedExit.relayPool.tier1Sources.map(relaySourceKey),
    )
    const t2Explicit = new Set(
      selectedExit.relayPool.tier2Sources.map(relaySourceKey),
    )
    nodes.push(
      ...buildTierNodes(
        tier1,
        t1Explicit,
        1,
        SWIMLANE_COL_X.tier1,
        callbacks.onRemoveRelay,
      ),
    )
    if (tierMode === 'split2_tier') {
      nodes.push(
        ...buildTierNodes(
          tier2,
          t2Explicit,
          2,
          SWIMLANE_COL_X.tier2,
          callbacks.onRemoveRelay,
        ),
      )
    }
  }

  const exitX =
    tierMode === 'split2_tier'
      ? SWIMLANE_COL_X.exitSplit
      : SWIMLANE_COL_X.exitUnified
  nodes.push(
    ...buildExitNodes(
      exits,
      selectedExit?.id ?? null,
      exitX,
      callbacks.onSelectExit,
    ),
  )
  return nodes
}

export function findCanvasPhysicalNode(
  exit: ChainExit,
  canvasNodeId: string,
): { tier: 1 | 2; node: NodeRef } | null {
  const { tier1, tier2 } = collectSwimlaneRelayItems(
    exit,
    exit.relayPool.tierMode,
  )
  for (const item of tier1) {
    if (item.kind === 'node' && relayCanvasNodeId(1, item) === canvasNodeId) {
      return { tier: 1, node: item.node }
    }
  }
  for (const item of tier2) {
    if (item.kind === 'node' && relayCanvasNodeId(2, item) === canvasNodeId) {
      return { tier: 2, node: item.node }
    }
  }
  return null
}

export function isValidDagConnection(
  sourceId: string,
  targetId: string,
  exit: ChainExit | null,
): boolean {
  if (!exit || sourceId === targetId) {
    return false
  }
  const targetExitId = exitCanvasNodeId(exit.id)
  if (sourceId === LOCAL_DIRECT_NODE_ID) {
    return targetId === targetExitId
  }
  const sourceHop = findCanvasPhysicalNode(exit, sourceId)
  if (!sourceHop || isSameNodeRef(sourceHop.node, exit.exitNode)) {
    return false
  }
  if (targetId === targetExitId) {
    return true
  }
  if (exit.relayPool.tierMode !== 'split2_tier' || sourceHop.tier !== 1) {
    return false
  }
  const targetHop = findCanvasPhysicalNode(exit, targetId)
  if (
    !targetHop ||
    targetHop.tier !== 2 ||
    isSameNodeRef(sourceHop.node, targetHop.node)
  ) {
    return false
  }
  return !(
    sourceHop.node.entryDomain !== '' &&
    sourceHop.node.entryDomain === targetHop.node.entryDomain
  )
}
