import type {
  ChainExit,
  CustomProxyGroup,
  GraphEndpoint,
  ManualEdgePriority,
  ManualGraphEdge,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import {
  collectSwimlaneRelayItems,
  endpointIdentityKey,
  exitCanvasNodeId,
  isSameGraphEndpoint,
  isSameNodeRef,
  LOCAL_DIRECT_NODE_ID,
  packageMemberNodeId,
  relayCanvasNodeId,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/swimlaneItems'
import {
  createsCycle,
  exceedsMaxRelayHops,
} from '@/features/chain-workbench/tierSwitch'

export interface DagConnectionInput {
  source: string | null | undefined
  target: string | null | undefined
  sourceHandle?: string | null
  targetHandle?: string | null
}

interface ResolvedCanvasNode {
  endpoint: GraphEndpoint
  tier?: 1 | 2
  packageKey?: string
  relayItem?: RelaySourceItem
}

function itemToGraphEndpoint(item: RelaySourceItem): GraphEndpoint {
  switch (item.kind) {
    case 'node':
      return { kind: 'node', node: item.node }
    case 'subscription':
      return {
        kind: 'subscription',
        source_id: item.source_id,
        instance_id: item.instance_id ?? null,
      }
    case 'group':
      return {
        kind: 'group',
        source_id: item.source_id,
        group_name: item.group_name,
        instance_id: item.instance_id ?? null,
      }
    case 'customGroup':
      return {
        kind: 'customGroup',
        group_id: item.group_id,
        instance_id: item.instance_id ?? null,
      }
    case 'customPackage':
      return {
        kind: 'customPackage',
        package_id: item.package_id,
        instance_id: item.instance_id ?? null,
      }
  }
}

export function resolveCanvasNode(
  relayPool: RelayPoolConfig,
  canvasNodeId: string,
  allExits: ChainExit[],
  subscriptions: SubscriptionSummary[],
  exitNode?: NodeRef | null,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): ResolvedCanvasNode | null {
  if (canvasNodeId === LOCAL_DIRECT_NODE_ID) {
    return { endpoint: { kind: 'local' } }
  }
  if (allExits.some((e) => exitCanvasNodeId(e.id) === canvasNodeId)) {
    return { endpoint: { kind: 'exit' } }
  }
  const { tier1, tier2 } = collectSwimlaneRelayItems(relayPool)
  for (const [tier, items] of [[1, tier1] as const, [2, tier2] as const]) {
    for (const item of items) {
      const key = relaySourceKey(item)
      if (canvasNodeId === relayCanvasNodeId(tier, item)) {
        return {
          endpoint: itemToGraphEndpoint(item),
          tier,
          packageKey: item.kind === 'node' ? undefined : key,
          relayItem: item,
        }
      }
      if (item.kind !== 'node') {
        const members = resolvePackageMembers(
          item,
          subscriptions,
          relayPool.exclude,
          exitNode ?? null,
          workspaceExcluded,
          customGroups,
        )
        const match = members.find(
          (m) => canvasNodeId === packageMemberNodeId(tier, key, m),
        )
        if (match) {
          return {
            endpoint: { kind: 'node', node: match },
            tier,
            packageKey: key,
            relayItem: item,
          }
        }
      }
    }
  }
  return null
}

export function isValidDagConnection(
  conn: DagConnectionInput,
  exit: ChainExit,
  allExits: ChainExit[],
  subscriptions: SubscriptionSummary[],
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): boolean {
  if (!conn.source || !conn.target || conn.source === conn.target) return false
  if (conn.sourceHandle === 'left' || conn.targetHandle === 'right')
    return false
  const src = resolveCanvasNode(
    exit.relayPool,
    conn.source,
    allExits,
    subscriptions,
    exit.exitNode,
    workspaceExcluded,
    customGroups,
  )
  const targetExit =
    allExits.find((e) => exitCanvasNodeId(e.id) === conn.target) ?? exit
  const dst = resolveCanvasNode(
    exit.relayPool,
    conn.target,
    allExits,
    subscriptions,
    targetExit.exitNode,
    workspaceExcluded,
    customGroups,
  )
  if (!src || !dst) return false
  const sEp = src.endpoint
  const dEp = dst.endpoint
  if (
    sEp.kind === 'exit' ||
    dEp.kind === 'local' ||
    isSameGraphEndpoint(sEp, dEp)
  ) {
    return false
  }
  if (
    src.packageKey &&
    dst.packageKey &&
    src.tier === dst.tier &&
    src.packageKey === dst.packageKey
  ) {
    return false
  }
  const isExitNode = (ep: GraphEndpoint) =>
    ep.kind === 'node' &&
    (isSameNodeRef(ep.node, targetExit.exitNode) ||
      ep.node.fingerprint === targetExit.exitNode.fingerprint)
  if (isExitNode(sEp) || isExitNode(dEp)) return false
  if (sEp.kind === 'node' && dEp.kind === 'node') {
    if (sEp.node.fingerprint === dEp.node.fingerprint) return false
    if (sEp.node.entryDomain && sEp.node.entryDomain === dEp.node.entryDomain)
      return false
  }
  if (targetExit.relayPool.tierMode === 'split2_tier') {
    if (sEp.kind === 'local' && dEp.kind !== 'exit' && dst.tier === 2)
      return false
    if (
      sEp.kind !== 'local' &&
      dEp.kind !== 'exit' &&
      (src.tier !== 1 || dst.tier !== 2)
    ) {
      return false
    }
  }
  const exists = targetExit.manualRoute.edges.some(
    (e) => isSameGraphEndpoint(e.from, sEp) && isSameGraphEndpoint(e.to, dEp),
  )
  const maxHops = Math.max(1, targetExit.relayPool.maxHops || 2)
  return (
    !exists &&
    !createsCycle(targetExit.manualRoute.edges, sEp, dEp) &&
    !exceedsMaxRelayHops(targetExit.manualRoute.edges, sEp, dEp, maxHops)
  )
}

export function connectGraphEdge(
  exit: ChainExit,
  conn: DagConnectionInput,
  allExits: ChainExit[],
  subscriptions: SubscriptionSummary[],
  priority: ManualEdgePriority = 'backup',
  sourceOverride?: GraphEndpoint,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): ChainExit {
  if (!conn.source || !conn.target) return exit
  const srcEndpoint =
    sourceOverride ??
    resolveCanvasNode(
      exit.relayPool,
      conn.source,
      allExits,
      subscriptions,
      exit.exitNode,
      workspaceExcluded,
      customGroups,
    )?.endpoint
  const dstEndpoint = resolveCanvasNode(
    exit.relayPool,
    conn.target,
    allExits,
    subscriptions,
    exit.exitNode,
    workspaceExcluded,
    customGroups,
  )?.endpoint
  if (!srcEndpoint || !dstEndpoint) return exit
  if (
    !sourceOverride &&
    !isValidDagConnection(
      conn,
      exit,
      allExits,
      subscriptions,
      workspaceExcluded,
      customGroups,
    )
  ) {
    return exit
  }
  if (
    exit.manualRoute.edges.some(
      (e) =>
        isSameGraphEndpoint(e.from, srcEndpoint) &&
        isSameGraphEndpoint(e.to, dstEndpoint),
    )
  ) {
    return exit
  }
  const edgeId = `e_${endpointIdentityKey(srcEndpoint)}__${endpointIdentityKey(dstEndpoint)}_${Date.now().toString(36)}`
  const newEdge: ManualGraphEdge = {
    id: edgeId,
    from: srcEndpoint,
    to: dstEndpoint,
    sourceHandle: conn.sourceHandle ?? null,
    targetHandle: conn.targetHandle ?? null,
    priority,
  }
  return {
    ...exit,
    manualRoute: {
      ...exit.manualRoute,
      primary: null,
      backups: [],
      edges: [...exit.manualRoute.edges, newEdge],
    },
  }
}

export function removeGraphEdges(
  exit: ChainExit,
  edgeIds: string[],
): ChainExit {
  if (edgeIds.length === 0) return exit
  const removeSet = new Set(edgeIds)
  const nextEdges = exit.manualRoute.edges.filter((e) => !removeSet.has(e.id))
  if (nextEdges.length === exit.manualRoute.edges.length) return exit
  return { ...exit, manualRoute: { ...exit.manualRoute, edges: nextEdges } }
}

export function setGraphEdgesPriority(
  exit: ChainExit,
  edgeIds: string[],
  priority: ManualEdgePriority,
): ChainExit {
  if (edgeIds.length === 0) return exit
  const idSet = new Set(edgeIds)
  const edges = exit.manualRoute.edges.map((e) =>
    idSet.has(e.id) ? { ...e, priority } : e,
  )
  return { ...exit, manualRoute: { ...exit.manualRoute, edges } }
}

export function dropGraphEdgesFromList(
  edges: ManualGraphEdge[],
  removed: RelaySourceItem,
): ManualGraphEdge[] {
  const removedEp = itemToGraphEndpoint(removed)
  return edges.filter(
    (e) =>
      !isSameGraphEndpoint(e.from, removedEp) &&
      !isSameGraphEndpoint(e.to, removedEp),
  )
}

export function dropGraphEdgesForSource(
  exit: ChainExit,
  removed: RelaySourceItem,
): ChainExit['manualRoute'] {
  const keeps = (hops: NodeRef[]) =>
    removed.kind !== 'node' || !hops.some((h) => isSameNodeRef(h, removed.node))
  const { primary, backups, edges } = exit.manualRoute
  return {
    ...exit.manualRoute,
    primary: primary && keeps(primary.hops) ? primary : null,
    backups: backups.filter((b) => keeps(b.hops)),
    edges: dropGraphEdgesFromList(edges, removed),
  }
}
