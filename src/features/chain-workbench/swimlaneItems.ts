import type {
  ChainExit,
  NodeRef,
  RelaySourceItem,
  RelayTierMode,
  SubscriptionSummary,
} from '@/api/chain'

export function isSameNodeRef(a: NodeRef, b: NodeRef): boolean {
  return a.sourceId === b.sourceId && a.fingerprint === b.fingerprint
}

export function relaySourceKey(item: RelaySourceItem): string {
  switch (item.kind) {
    case 'node':
      return `node:${item.node.sourceId}:${item.node.fingerprint}`
    case 'group':
      return `group:${item.source_id}:${item.group_name}`
    case 'subscription':
      return `sub:${item.source_id}`
  }
}

export function isNodeExcludedByPatterns(
  node: NodeRef,
  patterns: readonly string[],
): boolean {
  const lower = node.displayName.toLowerCase()
  return patterns.some((raw) => {
    const pat = raw.trim()
    if (!pat) {
      return false
    }
    if (pat.startsWith('fp:')) {
      return node.fingerprint === pat.slice(3)
    }
    return lower.includes(pat.toLowerCase())
  })
}

export function countCapsuleMembers(
  item: RelaySourceItem,
  subscriptions: SubscriptionSummary[],
): { memberCount?: number; excludedCount?: number } {
  if (item.kind === 'node') {
    return {}
  }
  const sub = subscriptions.find((s) => s.sourceId === item.source_id)
  if (!sub) {
    return {}
  }
  if (item.kind === 'subscription') {
    const excluded = sub.nodes.filter((n) =>
      isNodeExcludedByPatterns(n, item.exclude),
    ).length
    return { memberCount: sub.nodes.length, excludedCount: excluded }
  }
  const group = sub.groups.find((g) => g.groupName === item.group_name)
  if (!group) {
    return {}
  }
  const fpSet = new Set(group.memberFingerprints)
  const members = sub.nodes.filter((n) => fpSet.has(n.fingerprint))
  const excluded = members.filter((n) =>
    isNodeExcludedByPatterns(n, item.exclude),
  ).length
  return { memberCount: members.length, excludedCount: excluded }
}

function appendUniqueNode(
  list: RelaySourceItem[],
  seen: Set<string>,
  node: NodeRef,
): void {
  const item: RelaySourceItem = { kind: 'node', node }
  const key = relaySourceKey(item)
  if (!seen.has(key)) {
    seen.add(key)
    list.push(item)
  }
}

export function collectSwimlaneRelayItems(
  exit: ChainExit,
  tierMode: RelayTierMode,
): { tier1: RelaySourceItem[]; tier2: RelaySourceItem[] } {
  const tier1 = [...exit.relayPool.tier1Sources]
  const tier2 =
    tierMode === 'split2_tier' ? [...exit.relayPool.tier2Sources] : []
  const t1Keys = new Set(tier1.map(relaySourceKey))
  const t2Keys = new Set(tier2.map(relaySourceKey))
  const specs = [
    ...(exit.manualRoute.primary ? [exit.manualRoute.primary] : []),
    ...exit.manualRoute.backups,
  ]

  for (const spec of specs) {
    if (spec.hops.length === 1 && spec.hops[0]) {
      const hopItem: RelaySourceItem = { kind: 'node', node: spec.hops[0] }
      const inT2Only =
        tierMode === 'split2_tier' &&
        t2Keys.has(relaySourceKey(hopItem)) &&
        !t1Keys.has(relaySourceKey(hopItem))
      if (!inT2Only) {
        appendUniqueNode(tier1, t1Keys, spec.hops[0])
      }
    } else if (spec.hops.length === 2 && spec.hops[0] && spec.hops[1]) {
      appendUniqueNode(tier1, t1Keys, spec.hops[0])
      if (tierMode === 'split2_tier') {
        appendUniqueNode(tier2, t2Keys, spec.hops[1])
      } else {
        appendUniqueNode(tier1, t1Keys, spec.hops[1])
      }
    }
  }
  return { tier1, tier2 }
}

export function describeRelaySource(item: RelaySourceItem): {
  label: string
  subtitle: string
} {
  switch (item.kind) {
    case 'node':
      return {
        label: item.node.displayName,
        subtitle: item.node.entryDomain || '物理节点 · 可手动连线',
      }
    case 'group':
      return {
        label: `分组胶囊 · ${item.group_name}`,
        subtitle: '订阅策略组 · 自动优选中继池',
      }
    case 'subscription':
      return {
        label: `整包订阅 · ${item.label}`,
        subtitle: '全量订阅池 · 自动筛选中继',
      }
  }
}

export function findPlacedCapsule(
  exit: ChainExit | null,
  targetKey: string,
): { tier: 1 | 2; exclude: string[] } | null {
  if (!exit) {
    return null
  }
  for (const item of exit.relayPool.tier1Sources) {
    if (relaySourceKey(item) === targetKey && item.kind !== 'node') {
      return { tier: 1, exclude: item.exclude }
    }
  }
  for (const item of exit.relayPool.tier2Sources) {
    if (relaySourceKey(item) === targetKey && item.kind !== 'node') {
      return { tier: 2, exclude: item.exclude }
    }
  }
  return null
}
