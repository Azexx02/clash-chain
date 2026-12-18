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
  WorkbenchBoard,
} from '@/api/chain'
import {
  removeGraphEdges,
  setGraphEdgesPriority,
  syncBoardSharedEdgesToExits,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import {
  isSameBasePackage,
  isSameNodeRef,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/swimlaneItems'

const MAX_PACKAGE_INSTANCES = 6

export function duplicateRelayPackageInPool(
  pool: RelayPoolConfig,
  tier: 1 | 2,
  sourceKey: string,
): RelayPoolConfig {
  const sourceList = tier === 2 ? pool.tier2Sources : pool.tier1Sources
  const idx = sourceList.findIndex((it) => relaySourceKey(it) === sourceKey)
  if (idx < 0) return pool
  const item = sourceList[idx]
  if (!item || item.kind === 'node') return pool

  const allItems = [
    ...pool.tier1Sources,
    ...(pool.tierMode === 'split2_tier' ? pool.tier2Sources : []),
  ]
  const usedIds = new Set<string>()
  for (const it of allItems) {
    if (it.kind !== 'node' && isSameBasePackage(it, item)) {
      usedIds.add(it.instance_id ?? '')
    }
  }

  let nextId: string | null = null
  for (let n = 2; n <= MAX_PACKAGE_INSTANCES; n += 1) {
    const candidate = String(n)
    if (!usedIds.has(candidate)) {
      nextId = candidate
      break
    }
  }
  if (!nextId) return pool

  const cloned: RelaySourceItem =
    item.kind === 'customPackage'
      ? {
          ...item,
          nodes: [...item.nodes],
          exclude: [...item.exclude],
          instance_id: nextId,
        }
      : {
          ...item,
          exclude: [...item.exclude],
          instance_id: nextId,
        }

  const nextList = [
    ...sourceList.slice(0, idx + 1),
    cloned,
    ...sourceList.slice(idx + 1),
  ]
  return tier === 2
    ? { ...pool, tier2Sources: nextList }
    : { ...pool, tier1Sources: nextList }
}

function dedupeNodes(nodes: NodeRef[]): NodeRef[] {
  const seen = new Set<string>()
  const out: NodeRef[] = []
  for (const node of nodes) {
    const key = `${node.sourceId}:${node.fingerprint}`
    if (seen.has(key)) continue
    seen.add(key)
    out.push(node)
  }
  return out
}

export function upsertCustomPackageInPool(
  pool: RelayPoolConfig,
  params: {
    tier: 1 | 2
    sourceKey?: string
    label: string
    nodes: NodeRef[]
  },
): RelayPoolConfig {
  const label = params.label.trim()
  const uniqueNodes = dedupeNodes(params.nodes)
  if (!label || uniqueNodes.length === 0) return pool

  if (params.sourceKey) {
    const target = [...pool.tier1Sources, ...pool.tier2Sources].find(
      (it) => relaySourceKey(it) === params.sourceKey,
    )
    if (!target || target.kind !== 'customPackage') return pool
    const targetPkgId = target.package_id
    const patchList = (items: RelaySourceItem[]) =>
      items.map((it) =>
        it.kind === 'customPackage' && it.package_id === targetPkgId
          ? { ...it, label, nodes: uniqueNodes }
          : it,
      )
    return {
      ...pool,
      tier1Sources: patchList(pool.tier1Sources),
      tier2Sources: patchList(pool.tier2Sources),
    }
  }

  const packageId = `cpkg_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`
  const created: RelaySourceItem = {
    kind: 'customPackage',
    package_id: packageId,
    label,
    nodes: uniqueNodes,
    exclude: [],
    instance_id: null,
  }
  if (params.tier === 2 && pool.tierMode === 'split2_tier') {
    return { ...pool, tier2Sources: [...pool.tier2Sources, created] }
  }
  return { ...pool, tier1Sources: [...pool.tier1Sources, created] }
}

function itemMatchesEndpoint(
  item: RelaySourceItem,
  ep: GraphEndpoint,
): boolean {
  if (ep.kind === 'node') {
    return item.kind === 'node' && isSameNodeRef(item.node, ep.node)
  }
  if (item.kind === 'subscription' && ep.kind === 'subscription') {
    return (
      item.source_id === ep.source_id &&
      (item.instance_id ?? null) === (ep.instance_id ?? null)
    )
  }
  if (item.kind === 'group' && ep.kind === 'group') {
    return (
      item.source_id === ep.source_id &&
      item.group_name === ep.group_name &&
      (item.instance_id ?? null) === (ep.instance_id ?? null)
    )
  }
  if (item.kind === 'customGroup' && ep.kind === 'customGroup') {
    return (
      item.group_id === ep.group_id &&
      (item.instance_id ?? null) === (ep.instance_id ?? null)
    )
  }
  if (item.kind === 'customPackage' && ep.kind === 'customPackage') {
    return (
      item.package_id === ep.package_id &&
      (item.instance_id ?? null) === (ep.instance_id ?? null)
    )
  }
  return false
}

function resolveEndpointTier(
  ep: GraphEndpoint,
  pool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
): 0 | 1 | 2 | 3 | null {
  if (ep.kind === 'local') return 0
  if (ep.kind === 'exit') return 3

  const inT1Direct = pool.tier1Sources.some((it) => itemMatchesEndpoint(it, ep))
  const inT2Direct = pool.tier2Sources.some((it) => itemMatchesEndpoint(it, ep))
  if (inT1Direct && !inT2Direct) return 1
  if (inT2Direct && !inT1Direct) return 2
  if (inT1Direct && inT2Direct) return null

  if (ep.kind !== 'node') return null
  const inPkg = (items: RelaySourceItem[]) =>
    items.some((it) => {
      if (it.kind === 'node') return false
      if (it.kind === 'customPackage') {
        return it.nodes.some((n) => isSameNodeRef(n, ep.node))
      }
      return resolvePackageMembers(
        it,
        subscriptions,
        pool.exclude,
        null,
        undefined,
        customGroups,
      ).some((m) => isSameNodeRef(m, ep.node))
    })
  const inT1Pkg = inPkg(pool.tier1Sources)
  const inT2Pkg = inPkg(pool.tier2Sources)
  if (inT1Pkg && !inT2Pkg) return 1
  if (inT2Pkg && !inT1Pkg) return 2
  return null
}

function isSplitEdgeValid(
  edge: ManualGraphEdge,
  pool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
): boolean {
  const srcTier = resolveEndpointTier(
    edge.from,
    pool,
    subscriptions,
    customGroups,
  )
  const dstTier = resolveEndpointTier(
    edge.to,
    pool,
    subscriptions,
    customGroups,
  )
  if (srcTier === null || dstTier === null) return true
  if (srcTier === 0 && dstTier === 2) return false
  return srcTier < dstTier
}

export function moveRelaySourceBetweenTiers(
  pool: RelayPoolConfig,
  sharedEdges: ManualGraphEdge[],
  boardExits: ChainExit[],
  fromTier: 1 | 2,
  toTier: 1 | 2,
  sourceKey: string,
  subscriptions: SubscriptionSummary[] = [],
  customGroups: CustomProxyGroup[] = [],
): {
  nextPool: RelayPoolConfig
  nextSharedEdges: ManualGraphEdge[]
  nextExits: ChainExit[]
} {
  if (pool.tierMode !== 'split2_tier' || fromTier === toTier) {
    return {
      nextPool: pool,
      nextSharedEdges: sharedEdges,
      nextExits: boardExits,
    }
  }
  const fromList = fromTier === 2 ? pool.tier2Sources : pool.tier1Sources
  const toList = toTier === 2 ? pool.tier2Sources : pool.tier1Sources
  const moving = fromList.find((it) => relaySourceKey(it) === sourceKey)
  if (!moving) {
    return {
      nextPool: pool,
      nextSharedEdges: sharedEdges,
      nextExits: boardExits,
    }
  }

  const nextFromList = fromList.filter((it) => relaySourceKey(it) !== sourceKey)
  const alreadyInTarget = toList.some((it) => relaySourceKey(it) === sourceKey)
  const nextToList = alreadyInTarget ? toList : [...toList, moving]
  const nextPool: RelayPoolConfig =
    fromTier === 1
      ? { ...pool, tier1Sources: nextFromList, tier2Sources: nextToList }
      : { ...pool, tier1Sources: nextToList, tier2Sources: nextFromList }

  const nextSharedEdges = sharedEdges.filter((edge) =>
    isSplitEdgeValid(edge, nextPool, subscriptions, customGroups),
  )
  const nextExits = syncPoolToBoardExits(nextPool, boardExits).map((exit) => ({
    ...exit,
    manualRoute: {
      ...exit.manualRoute,
      edges: exit.manualRoute.edges.filter((edge) =>
        isSplitEdgeValid(edge, nextPool, subscriptions, customGroups),
      ),
    },
  }))

  return { nextPool, nextSharedEdges, nextExits }
}

export function applyBoardEdgeUpdate(params: {
  boards: WorkbenchBoard[]
  activeBoard: WorkbenchBoard
  allExits: ChainExit[]
  boardExits: ChainExit[]
  edgeIds: string[]
  ownerExitId?: string
  mode: 'delete' | { priority: ManualEdgePriority }
}): { nextBoards: WorkbenchBoard[]; nextExits: ChainExit[] } | null {
  const {
    boards,
    activeBoard,
    allExits,
    boardExits,
    edgeIds,
    ownerExitId,
    mode,
  } = params
  if (edgeIds.length === 0) return null
  if (ownerExitId) {
    const target = boardExits.find((e) => e.id === ownerExitId)
    if (!target) return null
    const updated =
      mode === 'delete'
        ? removeGraphEdges(target, edgeIds)
        : setGraphEdgesPriority(target, edgeIds, mode.priority)
    return {
      nextBoards: boards,
      nextExits: allExits.map((e) => (e.id === target.id ? updated : e)),
    }
  }
  const idSet = new Set(edgeIds)
  const nextShared =
    mode === 'delete'
      ? activeBoard.sharedEdges.filter((e) => !idSet.has(e.id))
      : activeBoard.sharedEdges.map((e) =>
          idSet.has(e.id) ? { ...e, priority: mode.priority } : e,
        )
  const syncedExits = syncBoardSharedEdgesToExits(nextShared, boardExits)
  const byId = new Map(syncedExits.map((e) => [e.id, e]))
  return {
    nextBoards: boards.map((b) =>
      b.id === activeBoard.id ? { ...b, sharedEdges: nextShared } : b,
    ),
    nextExits: allExits.map((e) => byId.get(e.id) ?? e),
  }
}
