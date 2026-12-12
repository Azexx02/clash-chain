import { describe, expect, it } from 'vitest'

import type {
  ChainExit,
  ExitTelemetry,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { isValidDagConnection } from '@/features/chain-workbench/dagMutations'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import { computeSwimlaneLayout } from '@/features/chain-workbench/layout'
import {
  addRelaySourceToExit,
  addRelaySourceToPool,
  connectGraphEdge,
  createDefaultChainExit,
  snapshotPackageExclusions,
  splitSharedAndExitEdges,
  syncBoardSharedEdgesToExits,
} from '@/features/chain-workbench/mutations'
import {
  LOCAL_DIRECT_NODE_ID,
  capsuleExpandKey,
  countCapsuleMembers,
  exitCanvasNodeId,
  packageMemberNodeId,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/swimlaneItems'

const EXIT_1: NodeRef = {
  sourceId: 'sub_us',
  fingerprint: 'fp_us_1',
  displayName: 'US-Exit-1',
  entryDomain: 'us1.exit.example.com',
}
const EXIT_2: NodeRef = {
  sourceId: 'sub_jp',
  fingerprint: 'fp_jp_2',
  displayName: 'JP-Exit-2',
  entryDomain: 'jp2.exit.example.com',
}
const N_TRAFFIC: NodeRef = {
  sourceId: 'sub_hk',
  fingerprint: 'fp_traffic',
  displayName: '剩余流量: 7.05 GB',
  entryDomain: '127.0.0.1',
}
const N_HK_1: NodeRef = {
  sourceId: 'sub_hk',
  fingerprint: 'fp_hk_1',
  displayName: 'HK-01',
  entryDomain: 'hk1.example.com',
}
const N_HK_2: NodeRef = {
  sourceId: 'sub_hk',
  fingerprint: 'fp_hk_2',
  displayName: 'HK-02',
  entryDomain: 'hk2.example.com',
}

const SUBS: SubscriptionSummary[] = [
  {
    sourceId: 'sub_hk',
    label: 'SubHK',
    nodes: [N_TRAFFIC, N_HK_1, N_HK_2],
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

describe('workbench regression coverage for removed nodes, multi-instance, shared edges & visuals', () => {
  it('snapshots asset pool removals into newly dropped packages without affecting placed ones', () => {
    const pkg: RelaySourceItem = {
      kind: 'subscription',
      source_id: 'sub_hk',
      label: 'SubHK',
      exclude: [],
      instance_id: null,
    }
    const excludedSet = new Set([
      `${N_TRAFFIC.sourceId}:${N_TRAFFIC.fingerprint}`,
    ])
    const snappedPkg = snapshotPackageExclusions(pkg, excludedSet)
    const snappedExit = addRelaySourceToExit(
      createDefaultChainExit(EXIT_1, []),
      1,
      snappedPkg,
    )

    const counts = countCapsuleMembers(snappedPkg, SUBS)
    expect(counts.memberCount).toBe(2)

    const members = resolvePackageMembers(
      snappedPkg,
      SUBS,
      [],
      snappedExit.exitNode,
    )
    expect(members.map((m) => m.displayName)).toEqual(['HK-01', 'HK-02'])

    const expKey = capsuleExpandKey(1, relaySourceKey(snappedPkg))
    const { nodes: snappedNodes } = computeSwimlaneLayout(
      [snappedExit],
      snappedExit.id,
      snappedExit.relayPool,
      SUBS,
      {},
      new Set([expKey]),
    )
    expect(
      snappedNodes
        .filter((n) => n.type === 'packageMember')
        .map((n) => n.data.label),
    ).toEqual(['HK-01', 'HK-02'])

    // Already-placed package (without snapshot) keeps its own members intact
    const alreadyPlacedExit = addRelaySourceToExit(
      createDefaultChainExit(EXIT_1, []),
      1,
      pkg,
    )
    const { nodes: placedNodes } = computeSwimlaneLayout(
      [alreadyPlacedExit],
      alreadyPlacedExit.id,
      alreadyPlacedExit.relayPool,
      SUBS,
      {},
      new Set([capsuleExpandKey(1, relaySourceKey(pkg))]),
    )
    expect(
      placedNodes
        .filter((n) => n.type === 'packageMember')
        .map((n) => n.data.label),
    ).toEqual(['剩余流量: 7.05 GB', 'HK-01', 'HK-02'])
  })

  it('allows up to maxHops package instances in unified mode and chains across instances', () => {
    const pkgBase: RelaySourceItem = {
      kind: 'subscription',
      source_id: 'sub_hk',
      label: 'SubHK',
      exclude: [],
      instance_id: null,
    }
    let pool = addRelaySourceToPool(
      createDefaultChainExit(EXIT_1, []).relayPool,
      1,
      pkgBase,
    )
    pool = addRelaySourceToPool(pool, 1, pkgBase)
    pool = addRelaySourceToPool(pool, 1, pkgBase)
    expect(pool.tier1Sources).toHaveLength(2)
    expect(
      pool.tier1Sources[0]?.kind === 'subscription' &&
        pool.tier1Sources[0].instance_id,
    ).toBeNull()
    expect(
      pool.tier1Sources[1]?.kind === 'subscription' &&
        pool.tier1Sources[1].instance_id,
    ).toBe('2')

    const key1 = relaySourceKey(pool.tier1Sources[0]!)
    const key2 = relaySourceKey(pool.tier1Sources[1]!)
    expect(key1).not.toBe(key2)

    const exit: ChainExit = {
      ...createDefaultChainExit(EXIT_1, []),
      relayPool: pool,
    }
    const child1A = packageMemberNodeId(1, key1, N_HK_1)
    const child1B = packageMemberNodeId(1, key1, N_HK_2)
    const child2B = packageMemberNodeId(1, key2, N_HK_2)

    expect(
      isValidDagConnection(
        {
          source: child1A,
          target: child1B,
          sourceHandle: 'right',
          targetHandle: 'left',
        },
        exit,
        [exit],
        SUBS,
      ),
    ).toBe(false)
    expect(
      isValidDagConnection(
        {
          source: child1A,
          target: child2B,
          sourceHandle: 'right',
          targetHandle: 'left',
        },
        exit,
        [exit],
        SUBS,
      ),
    ).toBe(true)
  })

  it('shares non-exit upstream edges across exits on same board while keeping exit edges separate', () => {
    const relayItem: RelaySourceItem = { kind: 'node', node: N_HK_1 }
    const pool = addRelaySourceToPool(
      createDefaultChainExit(EXIT_1, []).relayPool,
      1,
      relayItem,
    )
    let exit1: ChainExit = {
      ...createDefaultChainExit(EXIT_1, []),
      relayPool: pool,
    }
    const exit2: ChainExit = {
      ...createDefaultChainExit(EXIT_2, [exit1]),
      relayPool: pool,
    }

    exit1 = connectGraphEdge(
      exit1,
      {
        source: LOCAL_DIRECT_NODE_ID,
        target: `t1:${relaySourceKey(relayItem)}`,
      },
      [exit1, exit2],
      SUBS,
      'backup',
    )
    exit1 = connectGraphEdge(
      exit1,
      {
        source: `t1:${relaySourceKey(relayItem)}`,
        target: exitCanvasNodeId(exit1.id),
      },
      [exit1, exit2],
      SUBS,
      'backup',
    )

    const { sharedEdges } = splitSharedAndExitEdges(exit1.manualRoute.edges)
    expect(sharedEdges).toHaveLength(1)
    const synced = syncBoardSharedEdgesToExits(sharedEdges, [exit1, exit2])
    expect(synced[0]?.manualRoute.edges).toHaveLength(2)
    expect(synced[1]?.manualRoute.edges).toHaveLength(1)
    expect(synced[1]?.manualRoute.edges[0]?.to.kind).not.toBe('exit')
  })

  it('colors wired manual segment blue and unwired trailing auto segment green per hop', () => {
    const itemA: RelaySourceItem = { kind: 'node', node: N_HK_1 }
    let exit = addRelaySourceToExit(
      createDefaultChainExit(EXIT_1, []),
      1,
      itemA,
    )
    exit = connectGraphEdge(
      exit,
      { source: LOCAL_DIRECT_NODE_ID, target: `t1:${relaySourceKey(itemA)}` },
      [exit],
      SUBS,
      'backup',
    )

    const telBackup: ExitTelemetry = {
      exitId: exit.id,
      state: { kind: 'manualRunning', active_path_obj: 'p1', degraded: false },
      activePathId: 'p1',
      activePathObj: null,
      activeOrigin: 'manual_backup',
      activeHops: [N_HK_1.displayName],
      baselineExitIp: null,
      observedExitIp: null,
      lastRttMs: null,
      lastThroughputKbps: null,
      shortlist: [],
      consecutiveFailures: 0,
      brokenPaths: [],
      lastCheckTs: null,
      activeTimeSlot: null,
      bottleneckHint: null,
      message: null,
    }

    const customEdges = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      telBackup,
      SUBS,
      new Set(),
    )
    expect(customEdges).toHaveLength(2)
    expect(customEdges[0]?.data?.label).toBe('自定义')
    expect(customEdges[0]?.data?.category).toBe('custom')
    expect(customEdges[0]?.data?.isActiveRoute).toBe(true)
    expect(customEdges[1]?.data?.category).toBe('auto')
    expect(customEdges[1]?.data?.label).toBe('自动优选')
    expect(customEdges.some((e) => e.data?.label?.includes('备选'))).toBe(false)

    const telAutoNullRtt: ExitTelemetry = {
      ...telBackup,
      activeOrigin: 'auto1_hop',
    }
    const autoEdges = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      telAutoNullRtt,
      SUBS,
      new Set(),
    )
    expect(autoEdges.some((e) => e.data?.label === '自动优选 · 自动优选')).toBe(
      false,
    )
  })
})
