import type {
  ChainExit,
  GraphEndpoint,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { type MessageMap, getT } from '@/locales/messages'

export function isSameNodeRef(a: NodeRef, b: NodeRef): boolean {
  return a.sourceId === b.sourceId && a.fingerprint === b.fingerprint
}

function nodeIdentityToken(node: NodeRef): string {
  return `${node.sourceId}:${node.fingerprint}`
}

export function isSameBasePackage(
  a: RelaySourceItem,
  b: RelaySourceItem,
): boolean {
  if (a.kind !== b.kind || a.kind === 'node' || b.kind === 'node') return false
  return (
    a.source_id === b.source_id &&
    (a.kind === 'subscription' ||
      (b.kind === 'group' && a.group_name === b.group_name))
  )
}

export function relaySourceKey(item: RelaySourceItem): string {
  if (item.kind === 'node') {
    return `node:${item.node.sourceId}:${item.node.fingerprint}`
  }
  const suffix = item.instance_id ? `#${item.instance_id}` : ''
  return item.kind === 'subscription'
    ? `sub:${item.source_id}${suffix}`
    : `group:${item.source_id}:${item.group_name}${suffix}`
}

export function countPlacedBasePackage(
  relayPool: RelayPoolConfig | null,
  sourceId: string,
  groupName?: string,
): { total: number; tier1: number; tier2: number } {
  if (!relayPool) return { total: 0, tier1: 0, tier2: 0 }
  const matches = (item: RelaySourceItem) =>
    groupName !== undefined
      ? item.kind === 'group' &&
        item.source_id === sourceId &&
        item.group_name === groupName
      : item.kind === 'subscription' && item.source_id === sourceId
  const tier1 = relayPool.tier1Sources.filter(matches).length
  const tier2 =
    relayPool.tierMode === 'split2_tier'
      ? relayPool.tier2Sources.filter(matches).length
      : 0
  return { total: tier1 + tier2, tier1, tier2 }
}

function isNodeExcludedByPatterns(node: NodeRef, patterns: string[]): boolean {
  if (patterns.length === 0) return false
  const lower = node.displayName.toLowerCase()
  return patterns.some((raw) => {
    const p = raw.trim()
    if (!p) return false
    if (p.startsWith('fp:')) return node.fingerprint === p.slice(3)
    return lower.includes(p.toLowerCase())
  })
}

export function countCapsuleMembers(
  item: RelaySourceItem,
  subscriptions: SubscriptionSummary[],
  workspaceExcluded?: ReadonlySet<string>,
): { memberCount?: number; excludedCount?: number } {
  if (item.kind === 'node') return {}
  const sub = subscriptions.find((s) => s.sourceId === item.source_id)
  if (!sub) return {}
  let nodes = sub.nodes
  if (item.kind === 'group') {
    const group = sub.groups.find((g) => g.groupName === item.group_name)
    if (!group) return {}
    const fpSet = new Set(group.memberFingerprints)
    nodes = sub.nodes.filter((n) => fpSet.has(n.fingerprint))
  }
  const activeInPool = workspaceExcluded
    ? nodes.filter((n) => !workspaceExcluded.has(nodeIdentityToken(n)))
    : nodes
  const excluded = activeInPool.filter((n) =>
    isNodeExcludedByPatterns(n, item.exclude),
  ).length
  return {
    memberCount: Math.max(0, activeInPool.length - excluded),
    excludedCount: excluded,
  }
}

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

export function describeRelaySource(
  item: RelaySourceItem,
  t: MessageMap = getT(),
): {
  label: string
  subtitle: string
} {
  switch (item.kind) {
    case 'node':
      return {
        label: item.node.displayName,
        subtitle: item.node.entryDomain || t.relayNodeSubDefault,
      }
    case 'group': {
      const badge = item.instance_id ? ` #${item.instance_id}` : ''
      return {
        label: `${t.groupCapsulePrefix}${item.group_name}${badge}`,
        subtitle: t.groupCapsuleSub,
      }
    }
    case 'subscription': {
      const badge = item.instance_id ? ` #${item.instance_id}` : ''
      return {
        label: `${t.subCapsulePrefix}${item.label}${badge}`,
        subtitle: t.subCapsuleSub,
      }
    }
  }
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
  node: NodeRef,
): string {
  return `pkg:${tier}:${packageKey}:${node.sourceId}:${node.fingerprint}`
}

export function exitCanvasNodeId(exitId: string): string {
  return `exit:${exitId}`
}

export function resolvePackageMembers(
  item: RelaySourceItem,
  subscriptions: SubscriptionSummary[],
  globalExclude: string[],
  exitNode?: NodeRef | null,
  workspaceExcluded?: ReadonlySet<string>,
): NodeRef[] {
  if (item.kind === 'node') return []
  const sub = subscriptions.find((s) => s.sourceId === item.source_id)
  if (!sub) return []
  let raw = sub.nodes
  if (item.kind === 'group') {
    const grp = sub.groups.find((g) => g.groupName === item.group_name)
    const fps = new Set(grp?.memberFingerprints ?? [])
    raw = sub.nodes.filter((n) => fps.has(n.fingerprint))
  }
  const seen = new Set<string>()
  return raw.filter((node) => {
    if (exitNode && isSameNodeRef(node, exitNode)) return false
    const key = nodeIdentityToken(node)
    if (workspaceExcluded?.has(key)) return false
    if (seen.has(key)) return false
    seen.add(key)
    if (isNodeExcludedByPatterns(node, globalExclude)) return false
    return !isNodeExcludedByPatterns(node, item.exclude)
  })
}

export function resolveEndpointNodeId(
  endpoint: GraphEndpoint,
  selectedExit: ChainExit | null,
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  fallbackToCapsule = false,
  workspaceExcluded?: ReadonlySet<string>,
): string | null {
  if (endpoint.kind === 'local') return LOCAL_DIRECT_NODE_ID
  if (endpoint.kind === 'exit') {
    return selectedExit ? exitCanvasNodeId(selectedExit.id) : null
  }
  const { tier1, tier2 } = collectSwimlaneRelayItems(relayPool)
  const checkTier = (tier: 1 | 2, items: RelaySourceItem[]): string | null => {
    for (const item of items) {
      if (
        endpoint.kind === 'subscription' &&
        item.kind === 'subscription' &&
        item.source_id === endpoint.source_id &&
        (item.instance_id ?? null) === (endpoint.instance_id ?? null)
      ) {
        return relayCanvasNodeId(tier, item)
      }
      if (
        endpoint.kind === 'group' &&
        item.kind === 'group' &&
        item.source_id === endpoint.source_id &&
        item.group_name === endpoint.group_name &&
        (item.instance_id ?? null) === (endpoint.instance_id ?? null)
      ) {
        return relayCanvasNodeId(tier, item)
      }
      if (
        endpoint.kind === 'node' &&
        item.kind === 'node' &&
        isSameNodeRef(item.node, endpoint.node)
      ) {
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
  }
}

export function collectConnectedHandlesMap(
  selectedExit: ChainExit | null,
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
): Map<string, Set<string>> {
  const map = new Map<string, Set<string>>()
  if (!selectedExit) return map
  const add = (nodeId: string | null, handle: string) => {
    if (!nodeId) return
    const existing = map.get(nodeId) ?? new Set<string>()
    existing.add(handle)
    map.set(nodeId, existing)
  }
  for (const edge of selectedExit.manualRoute.edges) {
    add(
      resolveEndpointNodeId(
        edge.from,
        selectedExit,
        relayPool,
        subscriptions,
        expandedCapsules,
        true,
        workspaceExcluded,
      ),
      edge.sourceHandle ?? 'right',
    )
    add(
      resolveEndpointNodeId(
        edge.to,
        selectedExit,
        relayPool,
        subscriptions,
        expandedCapsules,
        true,
        workspaceExcluded,
      ),
      edge.targetHandle ?? 'left',
    )
  }
  return map
}
