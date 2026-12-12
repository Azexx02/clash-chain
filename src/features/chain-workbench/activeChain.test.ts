import { describe, expect, it } from 'vitest'

import type {
  ExitTelemetry,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { isValidDagConnection } from '@/features/chain-workbench/dagMutations'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  addRelaySourceToExit,
  connectGraphEdge,
  createDefaultChainExit,
} from '@/features/chain-workbench/mutations'
import {
  capsuleExpandKey,
  exitCanvasNodeId,
  LOCAL_DIRECT_NODE_ID,
  packageMemberNodeId,
  relaySourceKey,
} from '@/features/chain-workbench/swimlaneItems'

const EXIT_NODE: NodeRef = {
  sourceId: 'sub_us',
  fingerprint: 'fp_us_1',
  displayName: 'US-Exit-1',
  entryDomain: 'us1.exit.example.com',
}

const NODE_A: NodeRef = {
  sourceId: 'sub_hk',
  fingerprint: 'fp_hk_1',
  displayName: 'HK-01',
  entryDomain: 'hk1.example.com',
}

const NO_RULES = {
  directCount: 0,
  rejectCount: 0,
  specializedGroups: [],
  sourceNodeCount: 0,
  genericMainGroup: null,
  genericProxyCount: 0,
  skippedCount: 0,
}

const BASE_SUBS: SubscriptionSummary[] = [
  {
    sourceId: 'sub_hk',
    label: 'SubHK',
    nodes: [NODE_A],
    groups: [],
    extractedRules: NO_RULES,
    warnings: [],
  },
]

describe('per-segment active coloring and duplicate-fingerprint guards', () => {
  it('colors unwired head segment green while wired tail segment stays blue', () => {
    const itemA: RelaySourceItem = { kind: 'node', node: NODE_A }
    const baseTail = addRelaySourceToExit(
      createDefaultChainExit(EXIT_NODE, []),
      1,
      itemA,
    )
    const tailExit = connectGraphEdge(
      baseTail,
      {
        source: `t1:${relaySourceKey(itemA)}`,
        target: exitCanvasNodeId(baseTail.id),
      },
      [baseTail],
      BASE_SUBS,
      'backup',
    )
    const telBackup: ExitTelemetry = {
      exitId: tailExit.id,
      state: { kind: 'manualRunning', active_path_obj: 'p1', degraded: false },
      activePathId: 'p1',
      activePathObj: null,
      activeOrigin: 'manual_backup',
      activeHops: [NODE_A.displayName],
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
    const symEdges = buildWorkbenchEdges(
      [tailExit],
      tailExit.id,
      tailExit.relayPool,
      telBackup,
      BASE_SUBS,
      new Set(),
    )
    const headAuto = symEdges.find((e) => e.source === LOCAL_DIRECT_NODE_ID)
    const tailManual = symEdges.find(
      (e) => e.target === exitCanvasNodeId(tailExit.id),
    )
    expect(headAuto?.data?.category).toBe('auto')
    expect(tailManual?.data?.category).toBe('custom')
  })

  it('rejects duplicate-fingerprint Node A -> Node A across subscriptions and exit match', () => {
    const mirrorA: NodeRef = {
      sourceId: 'sub_mirror',
      fingerprint: NODE_A.fingerprint,
      displayName: 'HK-01-Mirror',
      entryDomain: 'other-alias.example.com',
    }
    const itemA1: RelaySourceItem = { kind: 'node', node: NODE_A }
    const itemA2: RelaySourceItem = { kind: 'node', node: mirrorA }
    const itemExitDup: RelaySourceItem = {
      kind: 'node',
      node: {
        sourceId: 'sub_mirror',
        fingerprint: EXIT_NODE.fingerprint,
        displayName: 'US-Exit-Alias',
        entryDomain: 'us-alias.example.com',
      },
    }
    let exit = addRelaySourceToExit(
      createDefaultChainExit(EXIT_NODE, []),
      1,
      itemA1,
    )
    exit = addRelaySourceToExit(exit, 1, itemA2)
    exit = addRelaySourceToExit(exit, 1, itemExitDup)
    const subsWithMirror: SubscriptionSummary[] = [
      ...BASE_SUBS,
      {
        sourceId: 'sub_mirror',
        label: 'Mirror',
        nodes: [mirrorA, itemExitDup.node],
        groups: [],
        extractedRules: NO_RULES,
        warnings: [],
      },
    ]

    expect(
      isValidDagConnection(
        {
          source: `t1:${relaySourceKey(itemA1)}`,
          target: `t1:${relaySourceKey(itemA2)}`,
          sourceHandle: 'right',
          targetHandle: 'left',
        },
        exit,
        [exit],
        subsWithMirror,
      ),
    ).toBe(false)
    expect(
      isValidDagConnection(
        {
          source: LOCAL_DIRECT_NODE_ID,
          target: `t1:${relaySourceKey(itemExitDup)}`,
          sourceHandle: 'right',
          targetHandle: 'left',
        },
        exit,
        [exit],
        subsWithMirror,
      ),
    ).toBe(false)
  })

  it('routes active edge to member d when expanded or capsule when collapsed in mixed node + package pool', () => {
    const mkNode = (name: string, fp: string): NodeRef => ({
      sourceId: 'sub_mix',
      fingerprint: fp,
      displayName: name,
      entryDomain: 'shared.example.com',
    })
    const nodeB = mkNode('b', 'fp_b')
    const nodeC = mkNode('c', 'fp_c')
    const nodeD = mkNode('d', 'fp_d')
    const nodeE = mkNode('e', 'fp_e')
    const subs: SubscriptionSummary[] = [
      ...BASE_SUBS,
      {
        sourceId: 'sub_mix',
        label: 'MixPkg',
        nodes: [nodeB, nodeC, nodeD, nodeE],
        groups: [],
        extractedRules: NO_RULES,
        warnings: [],
      },
    ]
    const pkg: RelaySourceItem = {
      kind: 'subscription',
      source_id: 'sub_mix',
      label: 'MixPkg',
      exclude: [],
      instance_id: null,
    }
    let exit = addRelaySourceToExit(createDefaultChainExit(EXIT_NODE, []), 1, {
      kind: 'node',
      node: NODE_A,
    })
    exit = addRelaySourceToExit(exit, 1, pkg)
    const telD: ExitTelemetry = {
      exitId: exit.id,
      state: { kind: 'dormant' },
      activePathId: 'p_d',
      activePathObj: null,
      activeOrigin: 'auto1_hop',
      activeHops: ['d'],
      baselineExitIp: null,
      observedExitIp: null,
      lastRttMs: 45,
      lastThroughputKbps: null,
      shortlist: [],
      consecutiveFailures: 0,
      brokenPaths: [],
      lastCheckTs: null,
      activeTimeSlot: null,
      bottleneckHint: null,
      message: null,
    }

    const pkgKey = relaySourceKey(pkg)
    const expandedEdges = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      telD,
      subs,
      new Set([capsuleExpandKey(1, pkgKey)]),
    )
    const expectedMember = packageMemberNodeId(1, pkgKey, nodeD)
    expect(expandedEdges.map((e) => [e.source, e.target])).toEqual([
      [LOCAL_DIRECT_NODE_ID, expectedMember],
      [expectedMember, exitCanvasNodeId(exit.id)],
    ])

    const collapsedEdges = buildWorkbenchEdges(
      [exit],
      exit.id,
      exit.relayPool,
      telD,
      subs,
      new Set(),
    )
    const expectedCapsule = `t1:${pkgKey}`
    expect(collapsedEdges.map((e) => [e.source, e.target])).toEqual([
      [LOCAL_DIRECT_NODE_ID, expectedCapsule],
      [expectedCapsule, exitCanvasNodeId(exit.id)],
    ])
  })
})
