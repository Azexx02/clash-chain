import type {
  CustomProxyGroup,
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
  if (a.kind === 'subscription' && b.kind === 'subscription') {
    return a.source_id === b.source_id
  }
  if (a.kind === 'group' && b.kind === 'group') {
    return a.source_id === b.source_id && a.group_name === b.group_name
  }
  if (a.kind === 'customGroup' && b.kind === 'customGroup') {
    return a.group_id === b.group_id
  }
  if (a.kind === 'customPackage' && b.kind === 'customPackage') {
    return a.package_id === b.package_id
  }
  return false
}

export function relaySourceKey(item: RelaySourceItem): string {
  if (item.kind === 'node') {
    return `node:${item.node.sourceId}:${item.node.fingerprint}`
  }
  const suffix = item.instance_id ? `#${item.instance_id}` : ''
  switch (item.kind) {
    case 'subscription':
      return `sub:${item.source_id}${suffix}`
    case 'group':
      return `group:${item.source_id}:${item.group_name}${suffix}`
    case 'customGroup':
      return `cg:${item.group_id}${suffix}`
    case 'customPackage':
      return `cpkg:${item.package_id}${suffix}`
  }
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

function collectRawPackageNodes(
  item: RelaySourceItem,
  subscriptions: SubscriptionSummary[],
  customGroups: CustomProxyGroup[],
): NodeRef[] | null {
  if (item.kind === 'node') return null
  if (item.kind === 'customGroup') {
    const grp = customGroups.find((g) => g.id === item.group_id)
    return grp ? grp.members : []
  }
  if (item.kind === 'customPackage') {
    return item.nodes
  }
  const sub = subscriptions.find((s) => s.sourceId === item.source_id)
  if (!sub) return null
  if (item.kind === 'group') {
    const group = sub.groups.find((g) => g.groupName === item.group_name)
    if (!group) return null
    const fpSet = new Set(group.memberFingerprints)
    return sub.nodes.filter((n) => fpSet.has(n.fingerprint))
  }
  return sub.nodes
}

export function countCapsuleMembers(
  item: RelaySourceItem,
  subscriptions: SubscriptionSummary[],
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): { memberCount?: number; excludedCount?: number } {
  const nodes = collectRawPackageNodes(item, subscriptions, customGroups)
  if (!nodes) return {}
  const activeInPool = workspaceExcluded
    ? nodes.filter((n) => !workspaceExcluded.has(nodeIdentityToken(n)))
    : nodes
  const excluded =
    item.kind === 'node'
      ? 0
      : activeInPool.filter((n) => isNodeExcludedByPatterns(n, item.exclude))
          .length
  return {
    memberCount: Math.max(0, activeInPool.length - excluded),
    excludedCount: excluded,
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
    case 'customGroup': {
      const badge = item.instance_id ? ` #${item.instance_id}` : ''
      return {
        label: `${t.customGroupCapsulePrefix}${item.label}${badge}`,
        subtitle: t.customGroupCapsuleSub,
      }
    }
    case 'customPackage': {
      const badge = item.instance_id ? ` #${item.instance_id}` : ''
      return {
        label: `${t.customPkgCapsulePrefix}${item.label}${badge}`,
        subtitle: t.customPkgCapsuleSub,
      }
    }
  }
}

export function resolvePackageMembers(
  item: RelaySourceItem,
  subscriptions: SubscriptionSummary[],
  globalExclude: string[],
  exitNode?: NodeRef | null,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): NodeRef[] {
  if (item.kind === 'node') return []
  const raw = collectRawPackageNodes(item, subscriptions, customGroups)
  if (!raw) return []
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
