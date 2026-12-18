import type {
  ChainExit,
  CustomProxyGroup,
  ExitTelemetry,
  GraphEndpoint,
  RelayPoolConfig,
  SubscriptionSummary,
} from '@/api/chain'
import type { RouteEdgeCategory } from '@/features/chain-workbench/layout'
import {
  capsuleExpandKey,
  collectSwimlaneRelayItems,
  exitCanvasNodeId,
  isSameNodeRef,
  LOCAL_DIRECT_NODE_ID,
  packageMemberNodeId,
  relayCanvasNodeId,
  relaySourceKey,
  resolveEndpointNodeId,
  resolvePackageMembers,
} from '@/features/chain-workbench/swimlaneItems'

export function isCollapsedPackageEndpoint(
  endpoint: GraphEndpoint,
  relayPool: RelayPoolConfig,
  exit: ChainExit,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): boolean {
  if (endpoint.kind !== 'node') return false
  const { tier1, tier2 } = collectSwimlaneRelayItems(relayPool)
  const check = (tier: 1 | 2, items: typeof tier1) => {
    for (const item of items) {
      if (item.kind === 'node' && isSameNodeRef(item.node, endpoint.node)) {
        return false
      }
    }
    for (const item of items) {
      if (item.kind === 'node') continue
      const expKey = capsuleExpandKey(tier, relaySourceKey(item))
      if (expandedCapsules.has(expKey)) continue
      const members = resolvePackageMembers(
        item,
        subscriptions,
        relayPool.exclude,
        exit.exitNode,
        workspaceExcluded,
        customGroups,
      )
      if (members.some((m) => isSameNodeRef(m, endpoint.node))) return true
    }
    return false
  }
  return check(1, tier1) || check(2, tier2)
}

function resolveActiveHopCanvasId(
  hopName: string,
  relayPool: RelayPoolConfig,
  exit: ChainExit,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): string | null {
  const { tier1, tier2 } = collectSwimlaneRelayItems(relayPool)
  const entries: ReadonlyArray<readonly [1 | 2, typeof tier1]> = [
    [1, tier1],
    [2, tier2],
  ]
  for (const [tier, items] of entries) {
    for (const item of items) {
      if (item.kind === 'node' && item.node.displayName === hopName) {
        return relayCanvasNodeId(tier, item)
      }
    }
  }
  for (const [tier, items] of entries) {
    for (const item of items) {
      if (item.kind === 'node') continue
      const key = relaySourceKey(item)
      const members = resolvePackageMembers(
        item,
        subscriptions,
        relayPool.exclude,
        exit.exitNode,
        workspaceExcluded,
        customGroups,
      )
      const match = members.find((m) => m.displayName === hopName)
      if (match) {
        return expandedCapsules.has(capsuleExpandKey(tier, key))
          ? packageMemberNodeId(tier, key, match)
          : relayCanvasNodeId(tier, item)
      }
    }
  }
  return null
}

export function resolveActiveChainIds(
  selectedExit: ChainExit,
  relayPool: RelayPoolConfig,
  telemetry: ExitTelemetry | null,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): string[] | null {
  if (selectedExit.paused || !telemetry?.activePathId) return null
  const raw: string[] = [LOCAL_DIRECT_NODE_ID]
  for (const hopName of telemetry.activeHops) {
    const hid = resolveActiveHopCanvasId(
      hopName,
      relayPool,
      selectedExit,
      subscriptions,
      expandedCapsules,
      workspaceExcluded,
      customGroups,
    )
    if (!hid) return null
    raw.push(hid)
  }
  raw.push(exitCanvasNodeId(selectedExit.id))
  return raw.filter((id, idx) => idx === 0 || id !== raw[idx - 1])
}

function endpointCoversCanvasId(
  endpoint: GraphEndpoint,
  canvasId: string,
  selectedExit: ChainExit,
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): boolean {
  const resolved = resolveEndpointNodeId(
    endpoint,
    selectedExit,
    relayPool,
    subscriptions,
    expandedCapsules,
    true,
    workspaceExcluded,
    customGroups,
  )
  if (!resolved) return false
  if (resolved === canvasId) return true
  if (
    (endpoint.kind === 'subscription' ||
      endpoint.kind === 'group' ||
      endpoint.kind === 'customGroup' ||
      endpoint.kind === 'customPackage') &&
    resolved.startsWith('t')
  ) {
    return canvasId.startsWith(`pkg:${resolved.slice(1)}:`)
  }
  return false
}

export function resolveActiveSegmentCategory(
  srcCanvasId: string,
  dstCanvasId: string,
  selectedExit: ChainExit,
  relayPool: RelayPoolConfig,
  subscriptions: SubscriptionSummary[],
  expandedCapsules: ReadonlySet<string>,
  workspaceExcluded?: ReadonlySet<string>,
  customGroups: CustomProxyGroup[] = [],
): RouteEdgeCategory {
  let matchedCustom = false
  for (const edge of selectedExit.manualRoute.edges) {
    const coversSrc = endpointCoversCanvasId(
      edge.from,
      srcCanvasId,
      selectedExit,
      relayPool,
      subscriptions,
      expandedCapsules,
      workspaceExcluded,
      customGroups,
    )
    const coversDst = endpointCoversCanvasId(
      edge.to,
      dstCanvasId,
      selectedExit,
      relayPool,
      subscriptions,
      expandedCapsules,
      workspaceExcluded,
      customGroups,
    )
    if (!coversSrc || !coversDst) continue
    if (edge.priority === 'priority') return 'priority'
    matchedCustom = true
  }
  return matchedCustom ? 'custom' : 'auto'
}
