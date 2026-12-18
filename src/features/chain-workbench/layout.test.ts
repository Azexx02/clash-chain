import { describe, expect, it } from 'vitest'

import type {
  ChainExit,
  ExitTelemetry,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { isValidDagConnection } from '@/features/chain-workbench/dagMutations'
import {
  computeSwimlaneBounds,
  resolveZoneFromFlowX,
} from '@/features/chain-workbench/dnd'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  SWIMLANE_COL_WIDTH,
  SWIMLANE_COL_X,
  SWIMLANE_NODE_HEIGHT,
  computeSwimlaneLayout,
} from '@/features/chain-workbench/layout'
import {
  addRelaySourceToExit,
  connectGraphEdge,
  createDefaultChainExit,
  removeGraphEdges,
  removeMemberFromBoardPackage,
  setGraphEdgesPriority,
} from '@/features/chain-workbench/mutations'
import {
  LOCAL_DIRECT_NODE_ID,
  capsuleExpandKey,
  exitCanvasNodeId,
  packageMemberNodeId,
  relayCanvasNodeId,
  relaySourceKey,
  resolvePackageMembers,
} from '@/features/chain-workbench/swimlaneItems'

const mkNode = (src: string, id: string): NodeRef => ({
  sourceId: src,
  fingerprint: `fp_${id}`,
  displayName: id,
  entryDomain: `${id}.example.com`,
})

const NODE_EXIT = mkNode('sub_us', 'US-Static-01')
const NODE_EXIT_2 = mkNode('sub_jp', 'JP-Home-02')
const NODE_T1 = mkNode('sub_hk', 'HK-BGP-01')
const NODE_T2 = mkNode('sub_sg', 'SG-Transit-02')
const NODE_SAME_SUB_2 = mkNode('sub_hk', 'HK-BGP-02')

function mkSub(
  sourceId: string,
  label: string,
  nodes: NodeRef[],
  groups: SubscriptionSummary['groups'] = [],
): SubscriptionSummary {
  return {
    sourceId,
    label,
    nodes,
    groups,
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
  }
}

const SUBS: SubscriptionSummary[] = [
  mkSub(
    'sub_hk',
    'HK Pool',
    [NODE_T1, NODE_SAME_SUB_2],
    [
      {
        sourceId: 'sub_hk',
        groupName: 'HK-Group',
        memberFingerprints: [NODE_T1.fingerprint, NODE_SAME_SUB_2.fingerprint],
      },
    ],
  ),
  mkSub('sub_sg', 'SG Pool', [NODE_T2]),
]

function makeBaseExit(): ChainExit {
  return createDefaultChainExit(NODE_EXIT, [])
}

function wire(
  exit: ChainExit,
  source: string,
  target: string,
  priority: 'backup' | 'priority' = 'backup',
  sourceHandle = 'right',
  targetHandle = 'left',
): ChainExit {
  return connectGraphEdge(
    exit,
    { source, target, sourceHandle, targetHandle },
    [exit],
    SUBS,
    priority,
  )
}

describe('chain-workbench layout, packages, priority edges & boards', () => {
  it('provides 120px column channels, omits local outer box, and centers Local entry', () => {
    expect(
      SWIMLANE_COL_X.tier1 - (SWIMLANE_COL_X.local + SWIMLANE_COL_WIDTH),
    ).toBe(120)
    expect(
      SWIMLANE_COL_X.exitUnified - (SWIMLANE_COL_X.tier1 + SWIMLANE_COL_WIDTH),
    ).toBe(120)

    let exit = makeBaseExit()
    for (let i = 0; i < 3; i += 1) {
      exit = addRelaySourceToExit(exit, 1, {
        kind: 'node',
        node: {
          sourceId: 'sub_hk',
          fingerprint: `fp_${i}`,
          displayName: `Relay-${i}`,
          entryDomain: `r${i}.example.com`,
        },
      })
    }
    expect(
      computeSwimlaneBounds([exit], exit.relayPool).map((c) => c.key),
    ).toEqual(['relay1', 'exit'])
    const { nodes, columnHeight } = computeSwimlaneLayout(
      [exit],
      exit.id,
      exit.relayPool,
      [],
    )
    const local = nodes.find((n) => n.id === LOCAL_DIRECT_NODE_ID)
    expect(local?.position.y).toBe(
      Math.round((columnHeight - SWIMLANE_NODE_HEIGHT) / 2),
    )
    expect(resolveZoneFromFlowX(SWIMLANE_COL_X.tier1 + 20, false)).toBe(
      'relay1',
    )
    expect(resolveZoneFromFlowX(SWIMLANE_COL_X.exitUnified + 20, false)).toBe(
      'exit',
    )
  })

  it('supports priority/backup manual edges, toggle priority, and arrows/animation', () => {
    const itemA: RelaySourceItem = { kind: 'node', node: NODE_T1 }
    const itemB: RelaySourceItem = { kind: 'node', node: NODE_T2 }
    let exit = addRelaySourceToExit(
      addRelaySourceToExit(makeBaseExit(), 1, itemA),
      1,
      itemB,
    )
    const idA = relayCanvasNodeId(1, itemA)
    const idB = relayCanvasNodeId(1, itemB)

    exit = wire(exit, idA, idB, 'backup', 'bottom', 'top')
    exit = wire(exit, LOCAL_DIRECT_NODE_ID, idA, 'priority')
    expect(exit.manualRoute.edges[0]?.priority).toBe('backup')
    expect(exit.manualRoute.edges[1]?.priority).toBe('priority')

    const telemetry: ExitTelemetry = {
      exitId: exit.id,
      state: { kind: 'manualRunning', active_path_obj: 'p1', degraded: false },
      activePathId: 'p1',
      activePathObj: null,
      activeOrigin: 'manual_primary',
      activeHops: [NODE_T1.displayName, NODE_T2.displayName],
      baselineExitIp: null,
      observedExitIp: null,
      lastRttMs: 38,
      lastThroughputKbps: null,
      shortlist: [],
      consecutiveFailures: 0,
      brokenPaths: [],
      lastCheckTs: null,
      activeTimeSlot: null,
      bottleneckHint: null,
      message: null,
    }

    const rendered = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      telemetry,
      SUBS,
      new Set(),
    )
    expect(rendered).toHaveLength(3)
    expect(rendered.every((e) => Boolean(e.markerEnd))).toBe(true)
    const prioEdge = rendered.find((e) => e.source === LOCAL_DIRECT_NODE_ID)
    expect(prioEdge?.data?.priority).toBe('priority')
    expect(prioEdge?.data?.isActiveRoute).toBe(true)
    expect(prioEdge?.data?.label).toBe('★ 优先')

    const autoTail = rendered.find((e) => e.source === idB)
    expect(autoTail?.data?.variant).toBe('auto')
    expect(autoTail?.data?.category).toBe('auto')
    expect(autoTail?.data?.isActiveRoute).toBe(true)

    const toggled = setGraphEdgesPriority(
      exit,
      prioEdge?.data?.edgeIds ?? [],
      'backup',
    )
    expect(toggled.manualRoute.edges[1]?.priority).toBe('backup')
  })

  it('emits backdrop container, deletes child from package only, and prevents horizontal self-loop', () => {
    const pkgItem: RelaySourceItem = {
      kind: 'subscription',
      source_id: 'sub_hk',
      label: 'HK Pool',
      exclude: [],
      instance_id: null,
    }
    let exit = addRelaySourceToExit(makeBaseExit(), 1, pkgItem)
    const pkgKey = relaySourceKey(pkgItem)
    const pkgNodeId = relayCanvasNodeId(1, pkgItem)
    const expKey = capsuleExpandKey(1, pkgKey)
    const expanded = new Set([expKey])
    const childA = packageMemberNodeId(1, pkgKey, NODE_T1)
    const childB = packageMemberNodeId(1, pkgKey, NODE_SAME_SUB_2)

    const { nodes } = computeSwimlaneLayout(
      [exit],
      exit.id,
      exit.relayPool,
      SUBS,
      {},
      expanded,
    )
    expect(
      nodes.some((n) => n.type === 'packageGroup' && n.zIndex === -10),
    ).toBe(true)
    expect(
      isValidDagConnection(
        {
          source: childA,
          target: childB,
          sourceHandle: 'right',
          targetHandle: 'left',
        },
        exit,
        [exit],
        SUBS,
      ),
    ).toBe(false)

    exit = wire(exit, LOCAL_DIRECT_NODE_ID, childA)
    exit = wire(exit, LOCAL_DIRECT_NODE_ID, childB)
    const collapsed = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      null,
      SUBS,
      new Set(),
    )
    expect(collapsed).toHaveLength(1)
    expect(collapsed[0]?.target).toBe(pkgNodeId)
    expect(collapsed[0]?.data?.edgeIds).toHaveLength(2)

    // Telemetry with two collapsed hops from same package must not emit pkgNodeId -> pkgNodeId self-loop.
    const telemetry: ExitTelemetry = {
      exitId: exit.id,
      state: { kind: 'autoSteady', active_path_obj: 'p2' },
      activePathId: 'p2',
      activePathObj: null,
      activeOrigin: 'auto2_hop',
      activeHops: [NODE_T1.displayName, NODE_SAME_SUB_2.displayName],
      baselineExitIp: null,
      observedExitIp: null,
      lastRttMs: 50,
      lastThroughputKbps: null,
      shortlist: [],
      consecutiveFailures: 0,
      brokenPaths: [],
      lastCheckTs: null,
      activeTimeSlot: null,
      bottleneckHint: null,
      message: null,
    }
    const noSelfLoop = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      telemetry,
      SUBS,
      new Set(),
    )
    expect(noSelfLoop.every((e) => e.source !== e.target)).toBe(true)

    const removed = removeMemberFromBoardPackage(
      exit.relayPool,
      [],
      [exit],
      1,
      pkgKey,
      NODE_T1.fingerprint,
    )
    const updatedItem = removed.nextPool.tier1Sources[0]
    expect(
      updatedItem ? resolvePackageMembers(updatedItem, SUBS, [], null) : [],
    ).toEqual([NODE_SAME_SUB_2])
    expect(removed.nextExits[0]?.manualRoute.edges).toHaveLength(1)
    expect(SUBS[0]?.nodes).toHaveLength(2)
  })

  it('keeps other exit manual edges visible while scoping auto routes to selected exit', () => {
    const exit1 = makeBaseExit()
    const exit2 = createDefaultChainExit(NODE_EXIT_2, [exit1])
    const wired = wire(exit1, LOCAL_DIRECT_NODE_ID, exitCanvasNodeId(exit1.id))
    const edges = buildWorkbenchEdges(
      [wired, exit2],
      exit2.id,
      wired.relayPool,
      null,
      SUBS,
      new Set(),
    )
    expect(edges).toHaveLength(2)
    expect(
      edges.filter((e) => e.data?.variant === 'auto').map((e) => e.target),
    ).toEqual([exitCanvasNodeId(exit2.id)])
    expect(
      edges.find((e) => e.data?.variant === 'manual')?.data?.ownerExitId,
    ).toBe(exit1.id)
    const cleaned = removeGraphEdges(wired, [
      wired.manualRoute.edges[0]?.id ?? '',
    ])
    expect(cleaned.manualRoute.edges).toHaveLength(0)
  })
})
