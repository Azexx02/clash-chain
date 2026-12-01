import { describe, expect, it } from 'vitest'

import type { ChainExit, NodeRef, RelaySourceItem } from '@/api/chain'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  LOCAL_DIRECT_NODE_ID,
  SWIMLANE_COL_X,
  computeSwimlaneLayout,
  exitCanvasNodeId,
  isValidDagConnection,
  relayCanvasNodeId,
} from '@/features/chain-workbench/layout'
import {
  addRelaySourceToExit,
  connectManualDagEdge,
  createDefaultChainExit,
  promoteManualRoute,
  removeManualRoute,
  removeRelaySourceFromExit,
  toggleNodeExcludedInCapsule,
  updateRelaySourceExclude,
} from '@/features/chain-workbench/mutations'

const NODE_EXIT: NodeRef = {
  sourceId: 'sub_us',
  fingerprint: 'fp_us_exit_01',
  displayName: 'US-Static-01',
  entryDomain: 'us-exit.example.com',
}

const NODE_T1: NodeRef = {
  sourceId: 'sub_hk',
  fingerprint: 'fp_hk_relay_01',
  displayName: 'HK-BGP-01',
  entryDomain: 'hk1.relay.example.com',
}

const NODE_T2: NodeRef = {
  sourceId: 'sub_sg',
  fingerprint: 'fp_sg_relay_02',
  displayName: 'SG-Transit-02',
  entryDomain: 'sg2.relay.example.com',
}

const NODE_SAME_ENTRY: NodeRef = {
  sourceId: 'sub_hk',
  fingerprint: 'fp_hk_relay_99',
  displayName: 'HK-BGP-Duplicate',
  entryDomain: 'hk1.relay.example.com',
}

function makeBaseExit(): ChainExit {
  return createDefaultChainExit(NODE_EXIT, [])
}

describe('chain-workbench swimlane layout & DAG rules', () => {
  it('computes deterministic 2-column and 3-column coordinates', () => {
    const t1Item: RelaySourceItem = { kind: 'node', node: NODE_T1 }
    const t2Item: RelaySourceItem = { kind: 'node', node: NODE_T2 }
    let exit = addRelaySourceToExit(makeBaseExit(), 1, t1Item)
    exit = {
      ...exit,
      relayPool: { ...exit.relayPool, tierMode: 'split2_tier' },
    }
    exit = addRelaySourceToExit(exit, 2, t2Item)

    const nodesUnified = computeSwimlaneLayout([exit], exit.id, 'unified')
    expect(
      nodesUnified.find((n) => n.id === LOCAL_DIRECT_NODE_ID)?.position,
    ).toEqual({
      x: SWIMLANE_COL_X.local,
      y: 24,
    })
    expect(
      nodesUnified.find((n) => n.id === relayCanvasNodeId(1, t1Item))?.position,
    ).toEqual({
      x: SWIMLANE_COL_X.tier1,
      y: 24,
    })
    expect(
      nodesUnified.find((n) => n.id === exitCanvasNodeId(exit.id))?.position,
    ).toEqual({
      x: SWIMLANE_COL_X.exitUnified,
      y: 24,
    })

    const nodesSplit = computeSwimlaneLayout([exit], exit.id, 'split2_tier')
    expect(
      nodesSplit.find((n) => n.id === relayCanvasNodeId(1, t1Item))?.position.x,
    ).toBe(SWIMLANE_COL_X.tier1)
    expect(
      nodesSplit.find((n) => n.id === relayCanvasNodeId(2, t2Item))?.position.x,
    ).toBe(SWIMLANE_COL_X.tier2)
    expect(
      nodesSplit.find((n) => n.id === exitCanvasNodeId(exit.id))?.position.x,
    ).toBe(SWIMLANE_COL_X.exitSplit)
  })

  it('enforces strictly forward DAG edges and rejects loops or shared entries', () => {
    const t1Item: RelaySourceItem = { kind: 'node', node: NODE_T1 }
    const t2Item: RelaySourceItem = { kind: 'node', node: NODE_T2 }
    const sameEntryItem: RelaySourceItem = {
      kind: 'node',
      node: NODE_SAME_ENTRY,
    }
    const groupItem: RelaySourceItem = {
      kind: 'group',
      source_id: 'sub_hk',
      group_name: 'HK-Pool',
      exclude: [],
    }

    let exit = makeBaseExit()
    exit = {
      ...exit,
      relayPool: { ...exit.relayPool, tierMode: 'split2_tier' },
    }
    exit = addRelaySourceToExit(exit, 1, t1Item)
    exit = addRelaySourceToExit(exit, 1, groupItem)
    exit = addRelaySourceToExit(exit, 2, t2Item)
    exit = addRelaySourceToExit(exit, 2, sameEntryItem)

    const t1Id = relayCanvasNodeId(1, t1Item)
    const t2Id = relayCanvasNodeId(2, t2Item)
    const sameId = relayCanvasNodeId(2, sameEntryItem)
    const groupId = relayCanvasNodeId(1, groupItem)
    const exitId = exitCanvasNodeId(exit.id)

    expect(isValidDagConnection(LOCAL_DIRECT_NODE_ID, exitId, exit)).toBe(true)
    expect(isValidDagConnection(t1Id, t2Id, exit)).toBe(true)
    expect(isValidDagConnection(t2Id, exitId, exit)).toBe(true)

    expect(isValidDagConnection(exitId, t1Id, exit)).toBe(false)
    expect(isValidDagConnection(t2Id, t1Id, exit)).toBe(false)
    expect(isValidDagConnection(t1Id, t1Id, exit)).toBe(false)
    expect(isValidDagConnection(t1Id, sameId, exit)).toBe(false)
    expect(isValidDagConnection(groupId, exitId, exit)).toBe(false)
  })

  it('supports 0-hop, 2-hop upgrade, promote/remove and Auto vs Manual edges', () => {
    const t1Item: RelaySourceItem = { kind: 'node', node: NODE_T1 }
    const t2Item: RelaySourceItem = { kind: 'node', node: NODE_T2 }
    let exit = makeBaseExit()
    exit = {
      ...exit,
      relayPool: { ...exit.relayPool, tierMode: 'split2_tier' },
    }
    exit = addRelaySourceToExit(exit, 1, t1Item)
    exit = addRelaySourceToExit(exit, 2, t2Item)

    const autoEdges = buildWorkbenchEdges([exit], exit.id, {})
    expect(autoEdges).toHaveLength(1)
    expect(autoEdges[0]?.data?.variant).toBe('auto')
    expect(autoEdges[0]?.animated).toBe(true)

    const t1Id = relayCanvasNodeId(1, t1Item)
    const t2Id = relayCanvasNodeId(2, t2Item)
    const exitId = exitCanvasNodeId(exit.id)

    exit = connectManualDagEdge(exit, t2Id, exitId)
    exit = connectManualDagEdge(exit, t1Id, t2Id)
    expect(exit.manualRoute.primary?.hops).toHaveLength(2)

    exit = connectManualDagEdge(exit, LOCAL_DIRECT_NODE_ID, exitId)
    expect(exit.manualRoute.backups).toHaveLength(1)
    expect(exit.manualRoute.backups[0]?.hops).toHaveLength(0)

    const manualEdges = buildWorkbenchEdges([exit], exit.id, {})
    expect(
      manualEdges.filter((e) => e.data?.variant === 'primary'),
    ).toHaveLength(2)
    expect(
      manualEdges.filter((e) => e.data?.variant === 'backup'),
    ).toHaveLength(1)

    exit = promoteManualRoute(exit, 'backup:0')
    expect(exit.manualRoute.primary?.hops).toHaveLength(0)

    exit = removeManualRoute(exit, 'primary')
    expect(exit.manualRoute.primary?.hops).toHaveLength(2)

    exit = removeRelaySourceFromExit(
      exit,
      1,
      `node:${NODE_T1.sourceId}:${NODE_T1.fingerprint}`,
    )
    expect(exit.manualRoute.primary).toBeNull()
  })

  it('defaults directToExit to candidate and supports fp exclusion updates', () => {
    let exit = makeBaseExit()
    expect(exit.directToExit).toBe('candidate')

    const subItem: RelaySourceItem = {
      kind: 'subscription',
      source_id: 'sub_hk',
      label: 'HK-Sub',
      exclude: [],
    }
    exit = addRelaySourceToExit(exit, 1, subItem)
    exit = toggleNodeExcludedInCapsule(
      exit,
      1,
      'sub:sub_hk',
      NODE_T1.fingerprint,
    )
    expect(exit.relayPool.tier1Sources[0]).toMatchObject({
      kind: 'subscription',
      exclude: [`fp:${NODE_T1.fingerprint}`],
    })

    exit = updateRelaySourceExclude(exit, 1, 'sub:sub_hk', [])
    expect(exit.relayPool.tier1Sources[0]).toMatchObject({
      kind: 'subscription',
      exclude: [],
    })
  })
})
