import type {
  ChainExit,
  CustomProxyGroup,
  GraphEndpoint,
  ManualGraphEdge,
  RelayPoolConfig,
  RelaySourceItem,
  RelayTierMode,
  SubscriptionSummary,
} from '@/api/chain'
import {
  endpointIdentityKey,
  isSameNodeRef,
  relaySourceKey,
  resolvePackageMembers,
  switchRelayPoolTierMode,
} from '@/features/chain-workbench/swimlaneItems'

export function createsCycle(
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
    adj.set(u, [...(adj.get(u) ?? []), endpointIdentityKey(edge.to)])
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

export function exceedsMaxRelayHops(
  edges: ManualGraphEdge[],
  from: GraphEndpoint,
  to: GraphEndpoint,
  maxHops: number,
): boolean {
  const limit = Math.max(1, maxHops)
  const adj = new Map<string, string[]>()
  const nodes = new Set<string>()
  for (const pair of [...edges, { from, to }]) {
    const u = endpointIdentityKey(pair.from)
    const v = endpointIdentityKey(pair.to)
    if (u !== 'local' && u !== 'exit') nodes.add(u)
    if (v !== 'local' && v !== 'exit') nodes.add(v)
    if (u !== 'local' && v !== 'exit') {
      adj.set(u, [...(adj.get(u) ?? []), v])
    }
  }
  const memo = new Map<string, number>()
  const visiting = new Set<string>()
  const chainLen = (node: string): number => {
    const cached = memo.get(node)
    if (cached !== undefined) return cached
    if (visiting.has(node)) return limit + 1
    visiting.add(node)
    let best = 0
    for (const next of adj.get(node) ?? []) {
      best = Math.max(best, chainLen(next))
    }
    visiting.delete(node)
    const total = 1 + best
    memo.set(node, total)
    return total
  }
  for (const node of nodes) {
    if (chainLen(node) > limit) return true
  }
  return false
}

function itemMatchesGraphEndpoint(
  item: RelaySourceItem,
  ep: GraphEndpoint,
  poolExclude: string[],
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
): boolean {
  switch (ep.kind) {
    case 'local':
    case 'exit':
      return false
    case 'node':
      if (item.kind === 'node') return isSameNodeRef(item.node, ep.node)
      if (item.kind === 'customPackage') {
        return item.nodes.some((n) => isSameNodeRef(n, ep.node))
      }
      return resolvePackageMembers(
        item,
        subscriptions,
        poolExclude,
        null,
        undefined,
        customGroups,
      ).some((m) => isSameNodeRef(m, ep.node))
    case 'subscription':
      return (
        item.kind === 'subscription' &&
        item.source_id === ep.source_id &&
        (item.instance_id ?? null) === (ep.instance_id ?? null)
      )
    case 'group':
      return (
        item.kind === 'group' &&
        item.source_id === ep.source_id &&
        item.group_name === ep.group_name &&
        (item.instance_id ?? null) === (ep.instance_id ?? null)
      )
    case 'customGroup':
      return (
        item.kind === 'customGroup' &&
        item.group_id === ep.group_id &&
        (item.instance_id ?? null) === (ep.instance_id ?? null)
      )
    case 'customPackage':
      return (
        item.kind === 'customPackage' &&
        item.package_id === ep.package_id &&
        (item.instance_id ?? null) === (ep.instance_id ?? null)
      )
  }
}

function collectMatchedKeys(
  sources: RelaySourceItem[],
  ep: GraphEndpoint,
  poolExclude: string[],
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
  targetSet: Set<string>,
) {
  for (const item of sources) {
    if (
      itemMatchesGraphEndpoint(
        item,
        ep,
        poolExclude,
        subscriptions,
        customGroups,
      )
    ) {
      targetSet.add(relaySourceKey(item))
    }
  }
}

function resolveTierNumber(
  ep: GraphEndpoint,
  pool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
): 0 | 1 | 2 | 3 | null {
  if (ep.kind === 'local') return 0
  if (ep.kind === 'exit') return 3
  const inT1 = pool.tier1Sources.some((it) =>
    itemMatchesGraphEndpoint(it, ep, pool.exclude, subscriptions, customGroups),
  )
  const inT2 = pool.tier2Sources.some((it) =>
    itemMatchesGraphEndpoint(it, ep, pool.exclude, subscriptions, customGroups),
  )
  if (inT1 && !inT2) return 1
  if (inT2 && !inT1) return 2
  return null
}

function isEdgeValidInSplit(
  edge: ManualGraphEdge,
  pool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
): boolean {
  const fromTier = resolveTierNumber(
    edge.from,
    pool,
    subscriptions,
    customGroups,
  )
  const toTier = resolveTierNumber(edge.to, pool, subscriptions, customGroups)
  if (fromTier === null || toTier === null) return true
  if (fromTier === 0 && toTier === 2) return false
  return fromTier < toTier
}

export function switchExitTierMode(
  exit: ChainExit,
  mode: RelayTierMode,
  subscriptions: SubscriptionSummary[] = [],
  customGroups: CustomProxyGroup[] = [],
): ChainExit {
  if (mode === exit.relayPool.tierMode) return exit
  if (mode === 'unified') {
    return {
      ...exit,
      relayPool: switchRelayPoolTierMode(exit.relayPool, 'unified'),
    }
  }

  const baseSources = exit.relayPool.tier1Sources
  const exclude = exit.relayPool.exclude
  const t1LockedKeys = new Set<string>()
  const t2TargetKeys = new Set<string>()

  for (const edge of exit.manualRoute.edges) {
    if (edge.from.kind === 'local' && edge.to.kind !== 'exit') {
      collectMatchedKeys(
        baseSources,
        edge.to,
        exclude,
        subscriptions,
        customGroups,
        t1LockedKeys,
      )
    } else if (edge.from.kind !== 'local' && edge.to.kind !== 'exit') {
      collectMatchedKeys(
        baseSources,
        edge.from,
        exclude,
        subscriptions,
        customGroups,
        t1LockedKeys,
      )
      collectMatchedKeys(
        baseSources,
        edge.to,
        exclude,
        subscriptions,
        customGroups,
        t2TargetKeys,
      )
    }
  }

  const nextTier1: RelaySourceItem[] = []
  const nextTier2: RelaySourceItem[] = [...exit.relayPool.tier2Sources]
  const seenT2 = new Set(nextTier2.map(relaySourceKey))
  for (const item of baseSources) {
    const key = relaySourceKey(item)
    if (t2TargetKeys.has(key) && !t1LockedKeys.has(key)) {
      if (!seenT2.has(key)) {
        seenT2.add(key)
        nextTier2.push(item)
      }
    } else {
      nextTier1.push(item)
    }
  }

  const nextPool: RelayPoolConfig = {
    ...exit.relayPool,
    tierMode: 'split2_tier',
    tier1Sources: nextTier1,
    tier2Sources: nextTier2,
    maxHops: Math.max(2, exit.relayPool.maxHops || 2),
  }
  const validEdges = exit.manualRoute.edges.filter((edge) =>
    isEdgeValidInSplit(edge, nextPool, subscriptions, customGroups),
  )
  return {
    ...exit,
    relayPool: nextPool,
    manualRoute: { ...exit.manualRoute, edges: validEdges },
  }
}

function pruneEdgesToMaxHops(
  edges: ManualGraphEdge[],
  maxHops: number,
): ManualGraphEdge[] {
  const limit = Math.max(1, Math.round(maxHops))
  const relayEdges = edges.filter(
    (e) => e.from.kind !== 'local' && e.to.kind !== 'exit',
  )
  if (relayEdges.length === 0) return edges
  const prioritized = [
    ...relayEdges.filter((e) => e.priority === 'priority'),
    ...relayEdges.filter((e) => e.priority !== 'priority'),
  ]
  const keptRelay: ManualGraphEdge[] = []
  for (const edge of prioritized) {
    if (!exceedsMaxRelayHops(keptRelay, edge.from, edge.to, limit)) {
      keptRelay.push(edge)
    }
  }
  const keptIds = new Set(keptRelay.map((e) => e.id))
  return edges.filter(
    (e) => e.from.kind === 'local' || e.to.kind === 'exit' || keptIds.has(e.id),
  )
}

export function setExitMaxHops(
  exit: ChainExit,
  nextMaxHops: number,
): ChainExit {
  const clamped = Math.max(2, Math.min(4, Math.round(nextMaxHops)))
  const currentMax = exit.relayPool.maxHops || 2
  const currentAuto = exit.relayPool.autoMaxHops || 2
  const nextAuto = Math.min(clamped, Math.max(1, currentAuto))
  if (clamped === currentMax && nextAuto === currentAuto) return exit
  const okSpec = (s: NonNullable<ChainExit['manualRoute']['primary']>) =>
    s.hops.length <= clamped
  return {
    ...exit,
    relayPool: { ...exit.relayPool, maxHops: clamped, autoMaxHops: nextAuto },
    manualRoute: {
      ...exit.manualRoute,
      primary:
        exit.manualRoute.primary && okSpec(exit.manualRoute.primary)
          ? exit.manualRoute.primary
          : null,
      backups: exit.manualRoute.backups.filter(okSpec),
      edges: pruneEdgesToMaxHops(exit.manualRoute.edges, clamped),
    },
  }
}

export function setExitAutoMaxHops(
  exit: ChainExit,
  nextAutoMaxHops: number,
): ChainExit {
  const clampedAuto = Math.max(1, Math.min(4, Math.round(nextAutoMaxHops)))
  const currentMax = exit.relayPool.maxHops || 2
  const currentAuto = exit.relayPool.autoMaxHops || 2
  const nextMax = Math.max(2, Math.min(4, Math.max(currentMax, clampedAuto)))
  if (clampedAuto === currentAuto && nextMax === currentMax) return exit
  return {
    ...exit,
    relayPool: {
      ...exit.relayPool,
      maxHops: nextMax,
      autoMaxHops: clampedAuto,
    },
  }
}
