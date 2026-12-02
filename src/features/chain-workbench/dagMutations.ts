import type {
  ChainExit,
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

export function resolveCanvasNode(
  relayPool: RelayPoolConfig,
  canvasNodeId: string,
  allExits: ChainExit[],
  subscriptions: SubscriptionSummary[],
  exitNode?: NodeRef | null,
  workspaceExcluded?: ReadonlySet<string>,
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
        const endpoint: GraphEndpoint =
          item.kind === 'node'
            ? { kind: 'node', node: item.node }
            : item.kind === 'subscription'
              ? {
                  kind: 'subscription',
                  source_id: item.source_id,
                  instance_id: item.instance_id ?? null,
                }
              : {
                  kind: 'group',
                  source_id: item.source_id,
                  group_name: item.group_name,
                  instance_id: item.instance_id ?? null,
                }
        return {
          endpoint,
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

function createsCycle(
  edges: ManualGraphEdge[],
  from: GraphEndpoint,
  to: GraphEndpoint,
): boolean {
  const fromKey = endpointIdentityKey(from)
  const toKey = endpointIdentityKey(to)
  if (fromKey === toKey) return true
  const adj = new Map<string, string[]>()
  for (const edge of edges) {
    const u = endpointIdentityKey(edge.from)
    const v = endpointIdentityKey(edge.to)
    const list = adj.get(u) ?? []
    list.push(v)
    adj.set(u, list)
  }
  const stack = [toKey]
  const visited = new Set<string>()
  while (stack.length > 0) {
    const cur = stack.pop()
    if (!cur || visited.has(cur)) continue
    if (cur === fromKey) return true
    visited.add(cur)
    for (const next of adj.get(cur) ?? []) stack.push(next)
  }
  return false
}

export function isValidDagConnection(
  conn: DagConnectionInput,
  exit: ChainExit,
  allExits: ChainExit[],
  subscriptions: SubscriptionSummary[],
  workspaceExcluded?: ReadonlySet<string>,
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
  return !exists && !createsCycle(targetExit.manualRoute.edges, sEp, dEp)
}

export function connectGraphEdge(
  exit: ChainExit,
  conn: DagConnectionInput,
  allExits: ChainExit[],
  subscriptions: SubscriptionSummary[],
  priority: ManualEdgePriority = 'backup',
  sourceOverride?: GraphEndpoint,
  workspaceExcluded?: ReadonlySet<string>,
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
    )?.endpoint
  const dstEndpoint = resolveCanvasNode(
    exit.relayPool,
    conn.target,
    allExits,
    subscriptions,
    exit.exitNode,
    workspaceExcluded,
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
  return {
    ...exit,
    manualRoute: {
      ...exit.manualRoute,
      edges: exit.manualRoute.edges.map((e) =>
        idSet.has(e.id) ? { ...e, priority } : e,
      ),
    },
  }
}

function removedEndpointForSource(removed: RelaySourceItem): GraphEndpoint {
  if (removed.kind === 'node') return { kind: 'node', node: removed.node }
  if (removed.kind === 'subscription') {
    return {
      kind: 'subscription',
      source_id: removed.source_id,
      instance_id: removed.instance_id ?? null,
    }
  }
  return {
    kind: 'group',
    source_id: removed.source_id,
    group_name: removed.group_name,
    instance_id: removed.instance_id ?? null,
  }
}

export function dropGraphEdgesFromList(
  edges: ManualGraphEdge[],
  removed: RelaySourceItem,
): ManualGraphEdge[] {
  const removedEp = removedEndpointForSource(removed)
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
  const keepsSpec = (hops: NodeRef[]) =>
    removed.kind !== 'node' || !hops.some((h) => isSameNodeRef(h, removed.node))
  return {
    ...exit.manualRoute,
    primary:
      exit.manualRoute.primary && keepsSpec(exit.manualRoute.primary.hops)
        ? exit.manualRoute.primary
        : null,
    backups: exit.manualRoute.backups.filter((b) => keepsSpec(b.hops)),
    edges: dropGraphEdgesFromList(exit.manualRoute.edges, removed),
  }
}
