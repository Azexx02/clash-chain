import { describe, expect, it } from 'vitest'

import type {
  ChainExit,
  CustomProxyGroup,
  ExitTelemetry,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import { computeSwimlaneLayout } from '@/features/chain-workbench/layout'
import {
  addRelaySourceToPool,
  connectGraphEdge,
  createDefaultChainExit,
  syncBoardSharedEdgesToExits,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import {
  duplicateRelayPackageInPool,
  moveRelaySourceBetweenTiers,
  upsertCustomPackageInPool,
} from '@/features/chain-workbench/packageMutations'
import {
  LOCAL_DIRECT_NODE_ID,
  exitCanvasNodeId,
  relayCanvasNodeId,
  relaySourceKey,
  resolvePackageMembers,
  switchRelayPoolTierMode,
} from '@/features/chain-workbench/swimlaneItems'

const mkNode = (src: string, id: string): NodeRef => ({
  sourceId: src,
  fingerprint: `fp_${id}`,
  displayName: id,
  entryDomain: `${id}.example.com`,
})

const EXIT_A_NODE = mkNode('sub_us', 'US-A')
const EXIT_B_NODE = mkNode('sub_jp', 'JP-B')
const RELAY_1 = mkNode('sub_hk', 'HK-01')
const RELAY_2 = mkNode('sub_sg', 'SG-01')

const SUBS: SubscriptionSummary[] = [
  {
    sourceId: 'sub_hk',
    label: 'HK Pool',
    nodes: [RELAY_1],
    groups: [],
    extractedRules: {
      directCount: 0,
      rejectCount: 0,
      specializedGroups: [],
      sourceNodeCount: 0,
      genericMainGroup: null,
      genericProxyCount: 0,
      skippedCount: 0,
    },
    warnings: [],
  },
  {
    sourceId: 'sub_sg',
    label: 'SG Pool',
    nodes: [RELAY_2],
    groups: [],
    extractedRules: {
      directCount: 0,
      rejectCount: 0,
      specializedGroups: [],
      sourceNodeCount: 0,
      genericMainGroup: null,
      genericProxyCount: 0,
      skippedCount: 0,
    },
    warnings: [],
  },
]

function mkTelemetry(exitId: string, hops: string[]): ExitTelemetry {
  return {
    exitId,
    state: { kind: 'autoSteady', active_path_obj: 'p1' },
    activePathId: 'p1',
    activePathObj: null,
    activeOrigin: null,
    activeHops: hops,
    baselineExitIp: null,
    observedExitIp: null,
    lastRttMs: 85,
    lastThroughputKbps: null,
    shortlist: [],
    consecutiveFailures: 0,
    brokenPaths: [],
    lastCheckTs: null,
    activeTimeSlot: null,
    bottleneckHint: null,
    message: null,
  }
}

describe('multi-exit manual edges & active route visibility', () => {
  it('shows custom edges for all board exits simultaneously while auto route follows selected exit only', () => {
    const relayItem: RelaySourceItem = { kind: 'node', node: RELAY_1 }
    const baseA = createDefaultChainExit(EXIT_A_NODE, [])
    const baseB = createDefaultChainExit(EXIT_B_NODE, [baseA])
    const pool = addRelaySourceToPool(baseA.relayPool, 1, relayItem)
    const [syncedA, syncedB] = syncPoolToBoardExits(pool, [baseA, baseB])
    if (!syncedA || !syncedB) throw new Error('missing exits')

    const relayCid = relayCanvasNodeId(1, relayItem)
    const aWithLocal = connectGraphEdge(
      syncedA,
      { source: LOCAL_DIRECT_NODE_ID, target: relayCid },
      [syncedA, syncedB],
      SUBS,
    )
    const sharedEdges = aWithLocal.manualRoute.edges
    const bWired = connectGraphEdge(
      syncedB,
      { source: relayCid, target: exitCanvasNodeId(syncedB.id) },
      [syncedA, syncedB],
      SUBS,
    )
    const boardExits: ChainExit[] = syncBoardSharedEdgesToExits(sharedEdges, [
      aWithLocal,
      bWired,
    ])

    // When Exit A is selected: auto route targets Exit A, while Relay -> Exit B manual edge remains visible
    const edgesA = buildWorkbenchEdges(
      boardExits,
      syncedA.id,
      pool,
      mkTelemetry(syncedA.id, [RELAY_1.displayName]),
      SUBS,
      new Set(),
    )
    const manualToB = edgesA.find(
      (e) =>
        e.data?.variant === 'manual' &&
        e.target === exitCanvasNodeId(syncedB.id),
    )
    expect(manualToB?.data?.ownerExitId).toBe(syncedB.id)
    expect(manualToB?.data?.isActiveRoute).toBe(false)
    expect(
      edgesA.filter((e) => e.id === `manual:${sharedEdges[0]?.id}`),
    ).toHaveLength(1)
    expect(
      edgesA.some(
        (e) =>
          e.data?.variant === 'auto' &&
          e.target === exitCanvasNodeId(syncedA.id),
      ),
    ).toBe(true)
    expect(
      edgesA.some(
        (e) =>
          e.data?.variant === 'auto' &&
          e.target === exitCanvasNodeId(syncedB.id),
      ),
    ).toBe(false)

    // Switch focus to Exit B: auto route switches to Exit B while Exit A & Exit B manual edges remain
    const edgesB = buildWorkbenchEdges(
      boardExits,
      syncedB.id,
      pool,
      mkTelemetry(syncedB.id, [RELAY_1.displayName]),
      SUBS,
      new Set(),
    )
    expect(
      edgesB.some(
        (e) =>
          e.data?.variant === 'manual' &&
          e.target === exitCanvasNodeId(syncedB.id) &&
          e.data.isActiveRoute,
      ),
    ).toBe(true)
    expect(
      edgesB.some(
        (e) =>
          e.data?.variant === 'auto' &&
          e.target === exitCanvasNodeId(syncedA.id),
      ),
    ).toBe(false)
  })
})

describe('customGroup, customPackage, duplication & tier migration', () => {
  it('resolves and lays out customGroup and customPackage relay capsules', () => {
    const baseExit = createDefaultChainExit(EXIT_A_NODE, [])
    const customGroups: CustomProxyGroup[] = [
      {
        id: 'cg_1',
        name: 'My-Custom-Group',
        groupType: 'select',
        exitIds: [baseExit.id],
        members: [RELAY_1],
        url: 'https://cp.cloudflare.com/generate_204',
        interval: 300,
      },
    ]
    const cgItem: RelaySourceItem = {
      kind: 'customGroup',
      group_id: 'cg_1',
      label: 'My-Custom-Group',
      exclude: [],
      instance_id: null,
    }
    let pool = addRelaySourceToPool(baseExit.relayPool, 1, cgItem)
    pool = upsertCustomPackageInPool(pool, {
      tier: 1,
      label: 'Board-Pkg',
      nodes: [RELAY_2],
    })

    expect(
      resolvePackageMembers(cgItem, SUBS, [], null, undefined, customGroups),
    ).toHaveLength(1)

    const { nodes } = computeSwimlaneLayout(
      [{ ...baseExit, relayPool: pool }],
      baseExit.id,
      pool,
      SUBS,
      {},
      new Set(),
      undefined,
      undefined,
      customGroups,
    )
    const relayNodes = nodes.filter((n) => n.type === 'relayNode')
    expect(relayNodes).toHaveLength(2)
  })

  it('duplicates relay packages up to instance cap and prunes invalid edges when moving tiers', () => {
    const exitA = createDefaultChainExit(EXIT_A_NODE, [])
    let pool: RelayPoolConfig = {
      ...exitA.relayPool,
      tierMode: 'split2_tier',
    }
    pool = upsertCustomPackageInPool(pool, {
      tier: 1,
      label: 'HK-Custom',
      nodes: [RELAY_1],
    })
    const pkgItem = pool.tier1Sources[0]
    if (!pkgItem) throw new Error('expected customPackage')
    const pkgKey = relaySourceKey(pkgItem)

    pool = duplicateRelayPackageInPool(pool, 1, pkgKey)
    expect(pool.tier1Sources).toHaveLength(2)
    expect(
      pool.tier1Sources[1]?.kind !== 'node' &&
        pool.tier1Sources[1]?.instance_id,
    ).toBe('2')

    const t2Node: RelaySourceItem = { kind: 'node', node: RELAY_2 }
    pool = addRelaySourceToPool(pool, 2, t2Node)
    const baseSynced = { ...exitA, relayPool: pool }

    const eLocalToPkg = connectGraphEdge(
      baseSynced,
      {
        source: LOCAL_DIRECT_NODE_ID,
        target: relayCanvasNodeId(1, pkgItem),
      },
      [baseSynced],
      SUBS,
    )
    const withPkgToExit = connectGraphEdge(
      eLocalToPkg,
      {
        source: relayCanvasNodeId(1, pkgItem),
        target: exitCanvasNodeId(exitA.id),
      },
      [baseSynced],
      SUBS,
    )
    const { sharedEdges, exits } = {
      sharedEdges: withPkgToExit.manualRoute.edges.filter(
        (e) => e.to.kind !== 'exit',
      ),
      exits: [withPkgToExit],
    }

    const moved = moveRelaySourceBetweenTiers(
      pool,
      sharedEdges,
      exits,
      1,
      2,
      pkgKey,
      SUBS,
      [],
    )
    expect(moved.nextPool.tier1Sources).toHaveLength(1)
    expect(moved.nextPool.tier2Sources).toHaveLength(2)
    // Local -> Tier2 is forbidden in split2_tier and pruned
    expect(moved.nextSharedEdges).toHaveLength(0)
    // Pkg(Tier2) -> Exit remains valid
    expect(moved.nextExits[0]?.manualRoute.edges).toHaveLength(1)
  })

  it('merges tier2Sources into tier1Sources without duplicates when switching split2_tier to unified', () => {
    const exitA = createDefaultChainExit(EXIT_A_NODE, [])
    let pool: RelayPoolConfig = {
      ...exitA.relayPool,
      tierMode: 'split2_tier',
    }
    pool = upsertCustomPackageInPool(pool, {
      tier: 1,
      label: 'Relays',
      nodes: [RELAY_1],
    })
    const pkg1 = pool.tier1Sources[0]
    if (!pkg1) throw new Error('expected pkg1')
    pool = duplicateRelayPackageInPool(pool, 1, relaySourceKey(pkg1))
    const pkgCopy = pool.tier1Sources[1]
    if (!pkgCopy) throw new Error('expected pkgCopy')

    const dupNode: RelaySourceItem = { kind: 'node', node: RELAY_1 }
    const t2OnlyNode: RelaySourceItem = { kind: 'node', node: RELAY_2 }
    pool = {
      ...pool,
      tier1Sources: [pkg1, dupNode],
      tier2Sources: [pkgCopy, dupNode, t2OnlyNode],
    }

    const unified = switchRelayPoolTierMode(pool, 'unified')
    expect(unified.tierMode).toBe('unified')
    expect(unified.tier2Sources).toHaveLength(0)
    expect(unified.tier1Sources.map(relaySourceKey)).toEqual([
      relaySourceKey(pkg1),
      relaySourceKey(dupNode),
      relaySourceKey(pkgCopy),
      relaySourceKey(t2OnlyNode),
    ])

    const backToSplit = switchRelayPoolTierMode(unified, 'split2_tier')
    expect(backToSplit.tierMode).toBe('split2_tier')
    expect(backToSplit.tier1Sources).toHaveLength(4)
    expect(backToSplit.tier2Sources).toHaveLength(0)
  })
})
