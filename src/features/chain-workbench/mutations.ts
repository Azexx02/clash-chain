import type {
  ChainExit,
  ManualPathSpec,
  NodeRef,
  RelaySourceItem,
} from '@/api/chain'
import {
  LOCAL_DIRECT_NODE_ID,
  exitCanvasNodeId,
  findCanvasPhysicalNode,
  isSameNodeRef,
  isValidDagConnection,
  relaySourceKey,
} from '@/features/chain-workbench/layout'

function isSamePathSpec(a: ManualPathSpec, b: ManualPathSpec): boolean {
  if (a.hops.length !== b.hops.length) {
    return false
  }
  return a.hops.every((hop, idx) => {
    const other = b.hops[idx]
    return other !== undefined && isSameNodeRef(hop, other)
  })
}

export function createDefaultChainExit(
  node: NodeRef,
  existingExits: ChainExit[],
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

  return {
    id,
    displayName: `${node.displayName} 固定出口`,
    exitNode: node,
    directToExit: 'candidate',
    paused: false,
    relayPool: {
      tierMode: 'unified',
      tier1Sources: [],
      tier2Sources: [],
      exclude: [],
      maxPerEntry: 2,
    },
    manualRoute: {
      primary: null,
      backups: [],
      strictManualOnly: false,
    },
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
  const key = relaySourceKey(item)
  const list =
    tier === 2 && exit.relayPool.tierMode === 'split2_tier'
      ? exit.relayPool.tier2Sources
      : exit.relayPool.tier1Sources
  if (list.some((existing) => relaySourceKey(existing) === key)) {
    return exit
  }

  if (tier === 2 && exit.relayPool.tierMode === 'split2_tier') {
    return {
      ...exit,
      relayPool: {
        ...exit.relayPool,
        tier2Sources: [...exit.relayPool.tier2Sources, item],
      },
    }
  }
  return {
    ...exit,
    relayPool: {
      ...exit.relayPool,
      tier1Sources: [...exit.relayPool.tier1Sources, item],
    },
  }
}

function dropPathsContainingNode(
  exit: ChainExit,
  removedNode: NodeRef,
): ChainExit['manualRoute'] {
  const keepsNode = (spec: ManualPathSpec) =>
    !spec.hops.some((hop) => isSameNodeRef(hop, removedNode))
  const backups = exit.manualRoute.backups.filter(keepsNode)
  if (exit.manualRoute.primary && !keepsNode(exit.manualRoute.primary)) {
    return {
      ...exit.manualRoute,
      primary: backups[0] ?? null,
      backups: backups.slice(1),
    }
  }
  return { ...exit.manualRoute, backups }
}

export function removeRelaySourceFromExit(
  exit: ChainExit,
  tier: 1 | 2,
  sourceKey: string,
): ChainExit {
  const targetList =
    tier === 2 ? exit.relayPool.tier2Sources : exit.relayPool.tier1Sources
  const removed = targetList.find((item) => relaySourceKey(item) === sourceKey)
  const filtered = targetList.filter(
    (item) => relaySourceKey(item) !== sourceKey,
  )
  const nextPool =
    tier === 2
      ? { ...exit.relayPool, tier2Sources: filtered }
      : { ...exit.relayPool, tier1Sources: filtered }

  if (removed?.kind === 'node') {
    return {
      ...exit,
      relayPool: nextPool,
      manualRoute: dropPathsContainingNode(exit, removed.node),
    }
  }
  return { ...exit, relayPool: nextPool }
}

function upsertManualSpec(exit: ChainExit, spec: ManualPathSpec): ChainExit {
  const { primary, backups } = exit.manualRoute
  if (primary === null) {
    return {
      ...exit,
      manualRoute: { ...exit.manualRoute, primary: spec },
    }
  }
  if (
    isSamePathSpec(primary, spec) ||
    backups.some((item) => isSamePathSpec(item, spec))
  ) {
    return exit
  }
  return {
    ...exit,
    manualRoute: { ...exit.manualRoute, backups: [...backups, spec] },
  }
}

function upgradeSingleHopToTwoHop(
  spec: ManualPathSpec,
  hop1: NodeRef,
  hop2: NodeRef,
): { spec: ManualPathSpec; upgraded: boolean } {
  const only = spec.hops[0]
  if (spec.hops.length === 1 && only && isSameNodeRef(only, hop2)) {
    return { spec: { hops: [hop1, hop2] }, upgraded: true }
  }
  return { spec, upgraded: false }
}

export function connectManualDagEdge(
  exit: ChainExit,
  sourceId: string,
  targetId: string,
): ChainExit {
  if (!isValidDagConnection(sourceId, targetId, exit)) {
    return exit
  }
  if (sourceId === LOCAL_DIRECT_NODE_ID) {
    return upsertManualSpec(exit, { hops: [] })
  }
  const sourceHop = findCanvasPhysicalNode(exit, sourceId)
  if (!sourceHop) {
    return exit
  }
  if (targetId === exitCanvasNodeId(exit.id)) {
    return upsertManualSpec(exit, { hops: [sourceHop.node] })
  }
  const targetHop = findCanvasPhysicalNode(exit, targetId)
  if (!targetHop) {
    return exit
  }

  let upgradedAny = false
  let nextPrimary = exit.manualRoute.primary
  if (nextPrimary) {
    const res = upgradeSingleHopToTwoHop(
      nextPrimary,
      sourceHop.node,
      targetHop.node,
    )
    nextPrimary = res.spec
    upgradedAny = upgradedAny || res.upgraded
  }
  const nextBackups = exit.manualRoute.backups.map((b) => {
    const res = upgradeSingleHopToTwoHop(b, sourceHop.node, targetHop.node)
    upgradedAny = upgradedAny || res.upgraded
    return res.spec
  })
  if (upgradedAny) {
    return {
      ...exit,
      manualRoute: {
        ...exit.manualRoute,
        primary: nextPrimary,
        backups: nextBackups,
      },
    }
  }
  return upsertManualSpec(exit, { hops: [sourceHop.node, targetHop.node] })
}

export function promoteManualRoute(
  exit: ChainExit,
  routeSlot: string,
): ChainExit {
  if (!routeSlot.startsWith('backup:')) {
    return exit
  }
  const index = Number.parseInt(routeSlot.slice('backup:'.length), 10)
  const target = exit.manualRoute.backups[index]
  if (!target) {
    return exit
  }
  const rest = exit.manualRoute.backups.filter((_, idx) => idx !== index)
  if (exit.manualRoute.primary) {
    rest.splice(index, 0, exit.manualRoute.primary)
  }
  return {
    ...exit,
    manualRoute: {
      ...exit.manualRoute,
      primary: target,
      backups: rest,
    },
  }
}

export function removeManualRoute(
  exit: ChainExit,
  routeSlot: string,
): ChainExit {
  if (routeSlot === 'primary') {
    const [firstBackup, ...rest] = exit.manualRoute.backups
    return {
      ...exit,
      manualRoute: {
        ...exit.manualRoute,
        primary: firstBackup ?? null,
        backups: rest,
      },
    }
  }
  if (routeSlot.startsWith('backup:')) {
    const index = Number.parseInt(routeSlot.slice('backup:'.length), 10)
    return {
      ...exit,
      manualRoute: {
        ...exit.manualRoute,
        backups: exit.manualRoute.backups.filter((_, idx) => idx !== index),
      },
    }
  }
  return exit
}

export function updateRelaySourceExclude(
  exit: ChainExit,
  tier: 1 | 2,
  sourceKey: string,
  nextExclude: string[],
): ChainExit {
  const patchList = (list: RelaySourceItem[]) =>
    list.map((item) => {
      if (relaySourceKey(item) !== sourceKey || item.kind === 'node') {
        return item
      }
      return { ...item, exclude: nextExclude }
    })

  if (tier === 2) {
    return {
      ...exit,
      relayPool: {
        ...exit.relayPool,
        tier2Sources: patchList(exit.relayPool.tier2Sources),
      },
    }
  }
  return {
    ...exit,
    relayPool: {
      ...exit.relayPool,
      tier1Sources: patchList(exit.relayPool.tier1Sources),
    },
  }
}

export function toggleNodeExcludedInCapsule(
  exit: ChainExit,
  tier: 1 | 2,
  sourceKey: string,
  fingerprint: string,
): ChainExit {
  const list =
    tier === 2 ? exit.relayPool.tier2Sources : exit.relayPool.tier1Sources
  const target = list.find((item) => relaySourceKey(item) === sourceKey)
  if (!target || target.kind === 'node') {
    return exit
  }
  const token = `fp:${fingerprint}`
  const exists = target.exclude.includes(token)
  const nextExclude = exists
    ? target.exclude.filter((p) => p !== token)
    : [...target.exclude, token]
  return updateRelaySourceExclude(exit, tier, sourceKey, nextExclude)
}
