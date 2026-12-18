import type {
  ChainExit,
  GraphEndpoint,
  ManualGraphEdge,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
} from '@/api/chain'
import {
  connectGraphEdge,
  dropGraphEdgesFromList,
  dropGraphEdgesForSource,
  removeGraphEdges,
  setGraphEdgesPriority,
} from '@/features/chain-workbench/dagMutations'
import {
  endpointIdentityKey,
  isSameBasePackage,
  isSameNodeRef,
  relaySourceKey,
} from '@/features/chain-workbench/swimlaneItems'
import { createDefaultRelayPool } from '@/stores/topologyStore'

export { connectGraphEdge, removeGraphEdges, setGraphEdgesPriority }

function touchesExitNode(ep: GraphEndpoint, exit: ChainExit): boolean {
  return ep.kind === 'node' && isSameNodeRef(ep.node, exit.exitNode)
}

export function splitSharedAndExitEdges(edges: ManualGraphEdge[]): {
  sharedEdges: ManualGraphEdge[]
  exitEdges: ManualGraphEdge[]
} {
  return {
    sharedEdges: edges.filter((e) => e.to.kind !== 'exit'),
    exitEdges: edges.filter((e) => e.to.kind === 'exit'),
  }
}

export function syncBoardSharedEdgesToExits(
  sharedEdges: ManualGraphEdge[],
  boardExits: ChainExit[],
): ChainExit[] {
  return boardExits.map((exit) => {
    const merged: ManualGraphEdge[] = []
    const seen = new Set<string>()
    for (const edge of sharedEdges) {
      if (
        edge.to.kind === 'exit' ||
        touchesExitNode(edge.from, exit) ||
        touchesExitNode(edge.to, exit)
      ) {
        continue
      }
      const pairKey = `${endpointIdentityKey(edge.from)}->${endpointIdentityKey(edge.to)}`
      if (seen.has(pairKey)) continue
      seen.add(pairKey)
      merged.push(edge)
    }
    for (const edge of exit.manualRoute.edges) {
      if (edge.to.kind !== 'exit' || touchesExitNode(edge.from, exit)) {
        continue
      }
      const pairKey = `${endpointIdentityKey(edge.from)}->${endpointIdentityKey(edge.to)}`
      if (seen.has(pairKey)) continue
      seen.add(pairKey)
      merged.push(edge)
    }
    return {
      ...exit,
      manualRoute: { ...exit.manualRoute, edges: merged },
    }
  })
}

export function createDefaultChainExit(
  node: NodeRef,
  existingExits: ChainExit[],
  boardId = 'default',
  relayPool?: RelayPoolConfig,
  sharedEdges: ManualGraphEdge[] = [],
): ChainExit {
  const slug = node.fingerprint.replace(/[^a-zA-Z0-9_-]/g, '').slice(0, 8)
  const baseId = `exit_${slug || 'node'}`
  const usedIds = new Set(existingExits.map((e) => e.id))
  let id = baseId
  let suffix = 2
  while (usedIds.has(id)) {
    id = `${baseId}_${suffix}`
    suffix += 1
  }
  const created: ChainExit = {
    id,
    displayName: `${node.displayName} 固定出口`,
    exitNode: node,
    boardId,
    directToExit: 'candidate',
    paused: false,
    relayPool: relayPool ?? createDefaultRelayPool(),
    manualRoute: {
      primary: null,
      backups: [],
      edges: [],
      strictManualOnly: false,
    },
  }
  return syncBoardSharedEdgesToExits(sharedEdges, [created])[0] ?? created
}

export function addRelaySourceToPool(
  pool: RelayPoolConfig,
  tier: 1 | 2,
  item: RelaySourceItem,
): RelayPoolConfig {
  const toTier2 = tier === 2 && pool.tierMode === 'split2_tier'
  const list = toTier2 ? pool.tier2Sources : pool.tier1Sources
  if (item.kind === 'node') {
    const key = relaySourceKey(item)
    if (list.some((existing) => relaySourceKey(existing) === key)) {
      return pool
    }
    return toTier2
      ? { ...pool, tier2Sources: [...pool.tier2Sources, item] }
      : { ...pool, tier1Sources: [...pool.tier1Sources, item] }
  }

  const sameInTarget = list.filter((e) => isSameBasePackage(e, item))
  const limit =
    pool.tierMode === 'split2_tier' ? 1 : Math.max(1, pool.maxHops || 2)
  if (sameInTarget.length >= limit) {
    return pool
  }

  const allSame = [...pool.tier1Sources, ...pool.tier2Sources].filter((e) =>
    isSameBasePackage(e, item),
  )
  const usedInstances = new Set(
    allSame.map((e) => (e.kind !== 'node' ? (e.instance_id ?? '') : '')),
  )
  let nextInstanceId: string | null = null
  if (usedInstances.has('')) {
    let idx = 2
    while (usedInstances.has(String(idx))) idx += 1
    nextInstanceId = String(idx)
  }
  const materialized: RelaySourceItem = { ...item, instance_id: nextInstanceId }
  return toTier2
    ? { ...pool, tier2Sources: [...pool.tier2Sources, materialized] }
    : { ...pool, tier1Sources: [...pool.tier1Sources, materialized] }
}

export function removeRelaySourceFromPoolAndExits(
  pool: RelayPoolConfig,
  sharedEdges: ManualGraphEdge[],
  boardExits: ChainExit[],
  tier: 1 | 2,
  sourceKey: string,
): {
  nextPool: RelayPoolConfig
  nextSharedEdges: ManualGraphEdge[]
  nextExits: ChainExit[]
} {
  const targetList = tier === 2 ? pool.tier2Sources : pool.tier1Sources
  const removed = targetList.find((item) => relaySourceKey(item) === sourceKey)
  const filtered = targetList.filter(
    (item) => relaySourceKey(item) !== sourceKey,
  )
  const nextPool =
    tier === 2
      ? { ...pool, tier2Sources: filtered }
      : { ...pool, tier1Sources: filtered }
  const nextSharedEdges = removed
    ? dropGraphEdgesFromList(sharedEdges, removed)
    : sharedEdges
  const nextExits = removed
    ? boardExits.map((exit) => ({
        ...exit,
        relayPool: nextPool,
        manualRoute: dropGraphEdgesForSource(exit, removed),
      }))
    : boardExits.map((exit) => ({ ...exit, relayPool: nextPool }))
  return { nextPool, nextSharedEdges, nextExits }
}

function updateCapsuleExcludeInPool(
  pool: RelayPoolConfig,
  tier: 1 | 2,
  sourceKey: string,
  nextExclude: string[],
): RelayPoolConfig {
  const patchList = (list: RelaySourceItem[]) =>
    list.map((item) => {
      if (relaySourceKey(item) !== sourceKey || item.kind === 'node') {
        return item
      }
      return { ...item, exclude: nextExclude }
    })
  return tier === 2
    ? { ...pool, tier2Sources: patchList(pool.tier2Sources) }
    : { ...pool, tier1Sources: patchList(pool.tier1Sources) }
}

export function removeMemberFromBoardPackage(
  pool: RelayPoolConfig,
  sharedEdges: ManualGraphEdge[],
  boardExits: ChainExit[],
  tier: 1 | 2,
  sourceKey: string,
  fingerprint: string,
): {
  nextPool: RelayPoolConfig
  nextSharedEdges: ManualGraphEdge[]
  nextExits: ChainExit[]
} {
  const list = tier === 2 ? pool.tier2Sources : pool.tier1Sources
  const target = list.find((item) => relaySourceKey(item) === sourceKey)
  if (!target || target.kind === 'node') {
    return {
      nextPool: pool,
      nextSharedEdges: sharedEdges,
      nextExits: boardExits,
    }
  }

  let nextPool: RelayPoolConfig
  if (target.kind === 'customPackage') {
    const patchList = (items: RelaySourceItem[]) =>
      items.map((item) =>
        relaySourceKey(item) === sourceKey && item.kind === 'customPackage'
          ? {
              ...item,
              nodes: item.nodes.filter((n) => n.fingerprint !== fingerprint),
            }
          : item,
      )
    nextPool =
      tier === 2
        ? { ...pool, tier2Sources: patchList(pool.tier2Sources) }
        : { ...pool, tier1Sources: patchList(pool.tier1Sources) }
  } else {
    const token = `fp:${fingerprint}`
    const nextExclude = target.exclude.includes(token)
      ? target.exclude
      : [...target.exclude, token]
    nextPool = updateCapsuleExcludeInPool(pool, tier, sourceKey, nextExclude)
  }

  const allOtherSources = [
    ...nextPool.tier1Sources,
    ...nextPool.tier2Sources,
  ].filter((it) => it.kind !== 'node' && relaySourceKey(it) !== sourceKey)

  const stillPresentInOther = allOtherSources.some((it) => {
    if (target.kind === 'subscription' || target.kind === 'group') {
      return (
        (it.kind === 'subscription' || it.kind === 'group') &&
        it.source_id === target.source_id
      )
    }
    if (target.kind === 'customGroup') {
      return it.kind === 'customGroup' && it.group_id === target.group_id
    }
    if (target.kind === 'customPackage') {
      return (
        it.kind === 'customPackage' &&
        it.nodes.some((n) => n.fingerprint === fingerprint)
      )
    }
    return false
  })

  if (stillPresentInOther) {
    return {
      nextPool,
      nextSharedEdges: sharedEdges,
      nextExits: syncPoolToBoardExits(nextPool, boardExits),
    }
  }

  const keepsFp = (ep: GraphEndpoint) => {
    if (ep.kind !== 'node') return true
    if (target.kind === 'subscription' || target.kind === 'group') {
      return (
        ep.node.sourceId !== target.source_id ||
        ep.node.fingerprint !== fingerprint
      )
    }
    return ep.node.fingerprint !== fingerprint
  }
  const nextSharedEdges = sharedEdges.filter(
    (e) => keepsFp(e.from) && keepsFp(e.to),
  )
  const nextExits = boardExits.map((exit) => ({
    ...exit,
    relayPool: nextPool,
    manualRoute: {
      ...exit.manualRoute,
      edges: exit.manualRoute.edges.filter(
        (e) => keepsFp(e.from) && keepsFp(e.to),
      ),
    },
  }))
  return { nextPool, nextSharedEdges, nextExits }
}

export function syncPoolToBoardExits(
  pool: RelayPoolConfig,
  boardExits: ChainExit[],
): ChainExit[] {
  return boardExits.map((exit) => ({ ...exit, relayPool: pool }))
}

export function snapshotPackageExclusions(
  item: RelaySourceItem,
  excludedTokens: ReadonlySet<string>,
): RelaySourceItem {
  if (item.kind !== 'subscription' && item.kind !== 'group') return item
  const snapped: string[] = []
  for (const token of excludedTokens) {
    const idx = token.indexOf(':')
    if (idx <= 0 || token.slice(0, idx) !== item.source_id) continue
    snapped.push(`fp:${token.slice(idx + 1)}`)
  }
  if (snapped.length === 0) return item
  return {
    ...item,
    exclude: Array.from(new Set([...item.exclude, ...snapped])),
  }
}

export function addRelaySourceToExit(
  exit: ChainExit,
  tier: 1 | 2,
  item: RelaySourceItem,
): ChainExit {
  if (item.kind === 'node' && isSameNodeRef(item.node, exit.exitNode)) {
    return exit
  }
  return {
    ...exit,
    relayPool: addRelaySourceToPool(exit.relayPool, tier, item),
  }
}
