import type {
  ChainExit,
  CustomProxyGroup,
  GraphEndpoint,
  RelayPoolConfig,
  RelaySourceItem,
  RelayTierMode,
  SubscriptionSummary,
} from '@/api/chain'
import {
  isSameNodeRef,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/packageResolve'

export {
  countCapsuleMembers,
  countPlacedBasePackage,
  describeRelaySource,
  isSameBasePackage,
  isSameNodeRef,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/packageResolve'

export function collectSwimlaneRelayItems(relayPool: RelayPoolConfig): {
  tier1: RelaySourceItem[]
  tier2: RelaySourceItem[]
} {
  return {
    tier1: [...relayPool.tier1Sources],
    tier2:
      relayPool.tierMode === 'split2_tier' ? [...relayPool.tier2Sources] : [],
  }
}

export function switchRelayPoolTierMode(
  pool: RelayPoolConfig,
  mode: RelayTierMode,
): RelayPoolConfig {
  if (mode === pool.tierMode) return pool
  if (mode === 'unified') {
    const seen = new Set<string>()
    const merged: RelaySourceItem[] = []
    for (const item of [...pool.tier1Sources, ...pool.tier2Sources]) {
      const key = relaySourceKey(item)
      if (seen.has(key)) continue
      seen.add(key)
      merged.push(item)
    }
    return {
      ...pool,
      tierMode: 'unified',
      tier1Sources: merged,
      tier2Sources: [],
    }
  }
  return { ...pool, tierMode: 'split2_tier' }
}

export const LOCAL_DIRECT_NODE_ID = 'local-direct'

export function capsuleExpandKey(tier: 1 | 2, sourceKey: string): string {
  return `t${tier}:${sourceKey}`
}

export function relayCanvasNodeId(tier: 1 | 2, item: RelaySourceItem): string {
  return `t${tier}:${relaySourceKey(item)}`
}

export function packageMemberNodeId(
  tier: 1 | 2,
  packageKey: string,
  node: { sourceId: string; fingerprint: string },
): string {
  return `pkg:${tier}:${packageKey}:${node.sourceId}:${node.fingerprint}`
}

export function exitCanvasNodeId(exitId: string): string {
  return `exit:${exitId}`
}

function matchesRelayItemEndpoint(
  endpoint: GraphEndpoint,
  item: RelaySourceItem,
): boolean {
  if (
    endpoint.kind === 'subscription' &&
    item.kind === 'subscription' &&
    item.source_id === endpoint.source_id &&
    (item.instance_id ?? null) === (endpoint.instance_id ?? null)
  ) {
    return true
  }
  if (
    endpoint.kind === 'group' &&
    item.kind === 'group' &&
    item.source_id === endpoint.source_id &&
    item.group_name === endpoint.group_name &&
    (item.instance_id ?? null) === (endpoint.instance_id ?? null)
  ) {
    return true
  }
  if (
    endpoint.kind === 'customGroup' &&
    item.kind === 'customGroup' &&
    item.group_id === endpoint.group_id &&
    (item.instance_id ?? null) === (endpoint.instance_id ?? null)
  ) {
    return true
  }
  if (
    endpoint.kind === 'customPackage' &&
    item.kind === 'customPackage' &&
    item.package_id === endpoint.package_id &&
    (item.instance_id ?? null) === (endpoint.instance_id ?? null)
  ) {
    return true
  }
  return (
    endpoint.kind === 'node' &&
    item.kind === 'node' &&
    isSameNodeRef(item.node, endpoint.node)
  )
}

export function resolveEndpointNodeId(
  endpoint: GraphEndpoint,
  selectedExit: ChainExit | null,
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  fallbackToCapsule = false,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): string | null {
  if (endpoint.kind === 'local') return LOCAL_DIRECT_NODE_ID
  if (endpoint.kind === 'exit') {
    return selectedExit ? exitCanvasNodeId(selectedExit.id) : null
  }
  const { tier1, tier2 } = collectSwimlaneRelayItems(relayPool)
  const checkTier = (tier: 1 | 2, items: RelaySourceItem[]): string | null => {
    for (const item of items) {
      if (matchesRelayItemEndpoint(endpoint, item)) {
        return relayCanvasNodeId(tier, item)
      }
    }
    if (endpoint.kind === 'node') {
      const checkMembers = (wantExpanded: boolean): string | null => {
        for (const item of items) {
          if (item.kind === 'node') continue
          const key = relaySourceKey(item)
          const expKey = capsuleExpandKey(tier, key)
          const expanded = expandedCapsules.has(expKey)
          if (expanded !== wantExpanded) continue
          const members = resolvePackageMembers(
            item,
            subscriptions,
            relayPool.exclude,
            selectedExit?.exitNode ?? null,
            workspaceExcluded,
            customGroups,
          )
          if (members.some((m) => isSameNodeRef(m, endpoint.node))) {
            return expanded
              ? packageMemberNodeId(tier, key, endpoint.node)
              : relayCanvasNodeId(tier, item)
          }
        }
        return null
      }
      const exp = checkMembers(true)
      if (exp) return exp
      if (fallbackToCapsule) return checkMembers(false)
    }
    return null
  }
  return checkTier(1, tier1) ?? checkTier(2, tier2)
}

export function isSameGraphEndpoint(
  a: GraphEndpoint,
  b: GraphEndpoint,
): boolean {
  if (a.kind !== b.kind) return false
  switch (a.kind) {
    case 'local':
    case 'exit':
      return true
    case 'node':
      return b.kind === 'node' && isSameNodeRef(a.node, b.node)
    case 'subscription':
      return (
        b.kind === 'subscription' &&
        a.source_id === b.source_id &&
        (a.instance_id ?? null) === (b.instance_id ?? null)
      )
    case 'group':
      return (
        b.kind === 'group' &&
        a.source_id === b.source_id &&
        a.group_name === b.group_name &&
        (a.instance_id ?? null) === (b.instance_id ?? null)
      )
    case 'customGroup':
      return (
        b.kind === 'customGroup' &&
        a.group_id === b.group_id &&
        (a.instance_id ?? null) === (b.instance_id ?? null)
      )
    case 'customPackage':
      return (
        b.kind === 'customPackage' &&
        a.package_id === b.package_id &&
        (a.instance_id ?? null) === (b.instance_id ?? null)
      )
  }
}

export function endpointIdentityKey(ep: GraphEndpoint): string {
  switch (ep.kind) {
    case 'local':
      return 'local'
    case 'exit':
      return 'exit'
    case 'node':
      return `node:${ep.node.sourceId}:${ep.node.fingerprint}`
    case 'subscription':
      return `sub:${ep.source_id}${ep.instance_id ? `#${ep.instance_id}` : ''}`
    case 'group':
      return `grp:${ep.source_id}:${ep.group_name}${ep.instance_id ? `#${ep.instance_id}` : ''}`
    case 'customGroup':
      return `cg:${ep.group_id}${ep.instance_id ? `#${ep.instance_id}` : ''}`
    case 'customPackage':
      return `cpkg:${ep.package_id}${ep.instance_id ? `#${ep.instance_id}` : ''}`
  }
}

export function resolveVisualHandles(
  sourceId: string,
  targetId: string,
  rawSource: string | null | undefined,
  rawTarget: string | null | undefined,
  relayPool: RelayPoolConfig,
): { sourceHandle: string; targetHandle: string } {
  const sourceHandle = rawSource ?? 'right'
  const targetHandle = rawTarget ?? 'left'
  if (
    relayPool.tierMode === 'unified' &&
    sourceHandle === 'right' &&
    targetHandle === 'left'
  ) {
    const orderOf = (cid: string): number => {
      if (cid.startsWith('t1:')) {
        return relayPool.tier1Sources.findIndex(
          (it) => relayCanvasNodeId(1, it) === cid,
        )
      }
      if (cid.startsWith('pkg:1:')) {
        return relayPool.tier1Sources.findIndex((it) =>
          cid.startsWith(`pkg:1:${relaySourceKey(it)}:`),
        )
      }
      return -1
    }
    const srcIdx = orderOf(sourceId)
    const dstIdx = orderOf(targetId)
    if (srcIdx >= 0 && dstIdx >= 0 && srcIdx !== dstIdx) {
      return srcIdx < dstIdx
        ? { sourceHandle: 'bottom', targetHandle: 'top' }
        : { sourceHandle: 'top', targetHandle: 'bottom' }
    }
  }
  return { sourceHandle, targetHandle }
}

export function collectConnectedHandlesMap(
  boardExits: ChainExit[],
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): Map<string, Set<string>> {
  const map = new Map<string, Set<string>>()
  const add = (nodeId: string | null, handle: string) => {
    if (!nodeId) return
    const existing = map.get(nodeId) ?? new Set<string>()
    existing.add(handle)
    map.set(nodeId, existing)
  }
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
      if (!source || !target) continue
      const { sourceHandle, targetHandle } = resolveVisualHandles(
        source,
        target,
        edge.sourceHandle,
        edge.targetHandle,
        relayPool,
      )
      add(source, sourceHandle)
      add(target, targetHandle)
    }
  }
  return map
}
