import type { Edge, Node } from '@xyflow/react'

import type {
  ChainExit,
  CustomProxyGroup,
  ManualEdgePriority,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import {
  capsuleExpandKey,
  collectConnectedHandlesMap,
  collectSwimlaneRelayItems,
  countCapsuleMembers,
  describeRelaySource,
  exitCanvasNodeId,
  LOCAL_DIRECT_NODE_ID,
  packageMemberNodeId,
  relayCanvasNodeId,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/swimlaneItems'
import { type MessageMap, getT } from '@/locales/messages'

export type LocalDirectNodeData = {
  kind: 'localDirect'
  connectedHandles: string[]
}

export type RelayNodeData = {
  tier: 1 | 2
  sourceKind: RelaySourceItem['kind']
  sourceKey: string
  expandKey: string
  label: string
  subtitle: string
  removable: boolean
  nodeRef?: NodeRef
  memberCount?: number
  expanded?: boolean
  draggable?: boolean
  connectedHandles: string[]
  onRemove?: (tier: 1 | 2, sourceKey: string) => void
  onToggleExpand?: (expandKey: string) => void
}

export type PackageGroupNodeData = {
  tier: 1 | 2
  packageKey: string
  width: number
  height: number
}

export type PackageMemberNodeData = {
  tier: 1 | 2
  packageKey: string
  expandKey: string
  nodeRef: NodeRef
  label: string
  subtitle: string
  connectedHandles: string[]
  onRemoveMember?: (tier: 1 | 2, packageKey: string, fp: string) => void
}

export type ExitNodeData = {
  exitId: string
  displayName: string
  entryDomain: string
  paused: boolean
  hasManual: boolean
  hasAnchoredStart: boolean
  selected: boolean
  connectedHandles: string[]
  onSelect?: (exitId: string) => void
}

export type WorkbenchNode =
  | Node<LocalDirectNodeData, 'localDirect'>
  | Node<RelayNodeData, 'relayNode'>
  | Node<PackageGroupNodeData, 'packageGroup'>
  | Node<PackageMemberNodeData, 'packageMember'>
  | Node<ExitNodeData, 'exitNode'>

export type RouteEdgeCategory = 'auto' | 'custom' | 'priority'

type RouteEdgeData = {
  variant: 'auto' | 'manual'
  category: RouteEdgeCategory
  priority?: ManualEdgePriority
  isActiveRoute?: boolean
  edgeIds?: string[]
  ownerExitId?: string
  label: string
  deletable: boolean
  onDelete?: (edgeIds: string[], ownerExitId?: string) => void
  onTogglePriority?: (
    edgeIds: string[],
    nextPriority: ManualEdgePriority,
    ownerExitId?: string,
  ) => void
}

export type WorkbenchEdge = Edge<RouteEdgeData, 'routeEdge'>

export interface LayoutCallbacks {
  onRemoveRelay?: (tier: 1 | 2, sourceKey: string) => void
  onToggleExpand?: (expandKey: string) => void
  onRemoveMember?: (tier: 1 | 2, sourceKey: string, fp: string) => void
  onSelectExit?: (exitId: string) => void
}

export const SWIMLANE_COL_WIDTH = 240
export const SWIMLANE_EXIT_WIDTH = 256
export const SWIMLANE_COL_PAD = 16
export const SWIMLANE_NODE_HEIGHT = 76
export const SWIMLANE_CHILD_HEIGHT = 46
export const SWIMLANE_COL_X = {
  local: 24,
  tier1: 384,
  tier2: 744,
  exitUnified: 744,
  exitSplit: 1104,
} as const

function buildTierNodes(
  items: RelaySourceItem[],
  tier: 1 | 2,
  x: number,
  relayPool: RelayPoolConfig,
  selectedExit: ChainExit | null,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  connectedMap: Map<string, Set<string>>,
  callbacks: LayoutCallbacks,
  splitMode: boolean,
  customGroups: CustomProxyGroup[],
  workspaceExcluded?: ReadonlySet<string>,
  t: MessageMap = getT(),
): { nodes: WorkbenchNode[]; height: number } {
  const nodes: WorkbenchNode[] = []
  let y = 24
  for (const item of items) {
    const key = relaySourceKey(item)
    const expKey = capsuleExpandKey(tier, key)
    const nodeId = relayCanvasNodeId(tier, item)
    const expanded = item.kind !== 'node' && expandedCapsules.has(expKey)
    const { label, subtitle } = describeRelaySource(item, t)
    const counts =
      item.kind === 'node'
        ? undefined
        : countCapsuleMembers(
            item,
            subscriptions,
            workspaceExcluded,
            customGroups,
          )
    const members = expanded
      ? resolvePackageMembers(
          item,
          subscriptions,
          relayPool.exclude,
          selectedExit?.exitNode ?? null,
          workspaceExcluded,
          customGroups,
        )
      : []
    if (expanded) {
      nodes.push({
        id: `pkggroup:${tier}:${key}`,
        type: 'packageGroup',
        position: { x: x - 8, y: y - 8 },
        draggable: false,
        selectable: false,
        focusable: false,
        zIndex: -10,
        data: {
          tier,
          packageKey: key,
          width: SWIMLANE_COL_WIDTH + 16,
          height:
            SWIMLANE_NODE_HEIGHT +
            20 +
            members.length * (SWIMLANE_CHILD_HEIGHT + 6),
        },
      })
    }

    nodes.push({
      id: nodeId,
      type: 'relayNode',
      position: { x, y },
      draggable: splitMode,
      data: {
        tier,
        sourceKind: item.kind,
        sourceKey: key,
        expandKey: expKey,
        label,
        subtitle,
        removable: true,
        nodeRef: item.kind === 'node' ? item.node : undefined,
        memberCount: counts?.memberCount,
        expanded,
        draggable: splitMode,
        connectedHandles: Array.from(connectedMap.get(nodeId) ?? []),
        onRemove: callbacks.onRemoveRelay,
        onToggleExpand: callbacks.onToggleExpand,
      },
    })
    y += SWIMLANE_NODE_HEIGHT + 12

    for (const member of members) {
      const childId = packageMemberNodeId(tier, key, member)
      nodes.push({
        id: childId,
        type: 'packageMember',
        position: { x: x + 18, y },
        draggable: false,
        data: {
          tier,
          packageKey: key,
          expandKey: expKey,
          nodeRef: member,
          label: member.displayName,
          subtitle: member.entryDomain || t.pkgMemberSubDefault,
          connectedHandles: Array.from(connectedMap.get(childId) ?? []),
          onRemoveMember: callbacks.onRemoveMember,
        },
      })
      y += SWIMLANE_CHILD_HEIGHT + 6
    }
    if (expanded) y += 10
  }
  return { nodes, height: Math.max(180, y + 12) }
}

export function computeSwimlaneLayout(
  boardExits: ChainExit[],
  selectedExitId: string | null,
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  callbacks: LayoutCallbacks = {},
  expandedCapsules: ReadonlySet<string> = new Set(),
  workspaceExcluded?: ReadonlySet<string>,
  t: MessageMap = getT(),
  customGroups: CustomProxyGroup[] = [],
): { nodes: WorkbenchNode[]; columnHeight: number } {
  const selectedExit =
    boardExits.find((e) => e.id === selectedExitId) ?? boardExits[0] ?? null
  const splitMode = relayPool.tierMode === 'split2_tier'
  const connectedMap = collectConnectedHandlesMap(
    boardExits,
    relayPool,
    subscriptions,
    expandedCapsules,
    workspaceExcluded,
    customGroups,
  )
  const pools = collectSwimlaneRelayItems(relayPool)
  const t1 = buildTierNodes(
    pools.tier1,
    1,
    SWIMLANE_COL_X.tier1,
    relayPool,
    selectedExit,
    subscriptions,
    expandedCapsules,
    connectedMap,
    callbacks,
    splitMode,
    customGroups,
    workspaceExcluded,
    t,
  )
  const t2 = splitMode
    ? buildTierNodes(
        pools.tier2,
        2,
        SWIMLANE_COL_X.tier2,
        relayPool,
        selectedExit,
        subscriptions,
        expandedCapsules,
        connectedMap,
        callbacks,
        splitMode,
        customGroups,
        workspaceExcluded,
        t,
      )
    : { nodes: [], height: 180 }

  const exitX = splitMode
    ? SWIMLANE_COL_X.exitSplit
    : SWIMLANE_COL_X.exitUnified
  const columnHeight = Math.max(
    180,
    t1.height,
    t2.height,
    boardExits.length * 116 + 36,
  )
  const localY = Math.max(
    24,
    Math.round((columnHeight - SWIMLANE_NODE_HEIGHT) / 2),
  )

  const localNode: WorkbenchNode = {
    id: LOCAL_DIRECT_NODE_ID,
    type: 'localDirect',
    position: { x: SWIMLANE_COL_X.local, y: localY },
    draggable: false,
    data: {
      kind: 'localDirect',
      connectedHandles: Array.from(
        connectedMap.get(LOCAL_DIRECT_NODE_ID) ?? [],
      ),
    },
  }
  const exitNodes: WorkbenchNode[] = boardExits.map((exit, idx) => {
    const eid = exitCanvasNodeId(exit.id)
    return {
      id: eid,
      type: 'exitNode',
      position: { x: exitX, y: 24 + idx * 116 },
      draggable: false,
      data: {
        exitId: exit.id,
        displayName: exit.displayName,
        entryDomain: exit.exitNode.entryDomain,
        paused: exit.paused,
        hasManual: exit.manualRoute.edges.length > 0,
        hasAnchoredStart: exit.manualRoute.edges.some(
          (e) => e.from.kind === 'local',
        ),
        selected: exit.id === selectedExit?.id,
        connectedHandles: Array.from(connectedMap.get(eid) ?? []),
        onSelect: callbacks.onSelectExit,
      },
    }
  })
  return {
    nodes: [localNode, ...t1.nodes, ...t2.nodes, ...exitNodes],
    columnHeight,
  }
}
