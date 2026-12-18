import { describe, expect, it } from 'vitest'

import type { NodeRef, RelaySourceItem, SubscriptionSummary } from '@/api/chain'
import { isValidDagConnection } from '@/features/chain-workbench/dagMutations'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  addRelaySourceToPool,
  connectGraphEdge,
  createDefaultChainExit,
} from '@/features/chain-workbench/mutations'
import {
  LOCAL_DIRECT_NODE_ID,
  exitCanvasNodeId,
  relayCanvasNodeId,
} from '@/features/chain-workbench/swimlaneItems'
import {
  setExitAutoMaxHops,
  setExitMaxHops,
  switchExitTierMode,
} from '@/features/chain-workbench/tierSwitch'

const mkNode = (src: string, id: string): NodeRef => ({
  sourceId: src,
  fingerprint: `fp_${id}`,
  displayName: id,
  entryDomain: `${id}.example.com`,
})

const EXIT_NODE = mkNode('sub_us', 'US-Exit')
const RELAY_A = mkNode('sub_hk', 'HK-01')
const RELAY_B = mkNode('sub_sg', 'SG-01')
const RELAY_C = mkNode('sub_tw', 'TW-01')

const SUBS: SubscriptionSummary[] = ['sub_hk', 'sub_sg', 'sub_tw'].map(
  (sourceId, idx) => {
    const nodes = [[RELAY_A], [RELAY_B], [RELAY_C]][idx] ?? []
    return {
      sourceId,
      label: sourceId,
      nodes,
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
    }
  },
)

describe('switchExitTierMode & unified vertical handle normalization', () => {
  it('merges split2_tier into unified cleanly, normalizes A->B to bottom->top, and restores split2_tier back', () => {
    const itemA: RelaySourceItem = { kind: 'node', node: RELAY_A }
    const itemB: RelaySourceItem = { kind: 'node', node: RELAY_B }
    let exit = createDefaultChainExit(EXIT_NODE, [])
    exit = {
      ...exit,
      relayPool: { ...exit.relayPool, tierMode: 'split2_tier' },
    }
    exit = {
      ...exit,
      relayPool: addRelaySourceToPool(exit.relayPool, 1, itemA),
    }
    exit = {
      ...exit,
      relayPool: addRelaySourceToPool(exit.relayPool, 2, itemB),
    }

    const cidA1 = relayCanvasNodeId(1, itemA)
    const cidB2 = relayCanvasNodeId(2, itemB)
    exit = connectGraphEdge(
      exit,
      { source: LOCAL_DIRECT_NODE_ID, target: cidA1 },
      [exit],
      SUBS,
    )
    exit = connectGraphEdge(
      exit,
      {
        source: cidA1,
        target: cidB2,
        sourceHandle: 'right',
        targetHandle: 'left',
      },
      [exit],
      SUBS,
    )
    exit = connectGraphEdge(
      exit,
      { source: cidB2, target: exitCanvasNodeId(exit.id) },
      [exit],
      SUBS,
    )

    // Switch split2_tier -> unified: merges tier2, keeps all 3 edges, draws A->B vertically
    const unified = switchExitTierMode(exit, 'unified', SUBS)
    expect(unified.relayPool.tierMode).toBe('unified')
    expect(unified.relayPool.tier1Sources).toHaveLength(2)
    expect(unified.relayPool.tier2Sources).toHaveLength(0)
    expect(unified.manualRoute.edges).toHaveLength(3)

    const unifiedEdges = buildWorkbenchEdges(
      [unified],
      unified.id,
      unified.relayPool,
      null,
      SUBS,
      new Set(),
    )
    const aToB = unifiedEdges.find(
      (e) =>
        e.source === relayCanvasNodeId(1, itemA) &&
        e.target === relayCanvasNodeId(1, itemB),
    )
    expect(aToB?.sourceHandle).toBe('bottom')
    expect(aToB?.targetHandle).toBe('top')

    // Round-trip unified -> split2_tier: promotes B back to tier2 and keeps horizontal edge
    const resplit = switchExitTierMode(unified, 'split2_tier', SUBS)
    expect(resplit.relayPool.tierMode).toBe('split2_tier')
    expect(resplit.relayPool.tier1Sources).toHaveLength(1)
    expect(resplit.relayPool.tier2Sources).toHaveLength(1)
    expect(resplit.manualRoute.edges).toHaveLength(3)

    const splitEdges = buildWorkbenchEdges(
      [resplit],
      resplit.id,
      resplit.relayPool,
      null,
      SUBS,
      new Set(),
    )
    const splitAToB = splitEdges.find(
      (e) => e.source === cidA1 && e.target === cidB2,
    )
    expect(splitAToB?.sourceHandle).toBe('right')
    expect(splitAToB?.targetHandle).toBe('left')
  })

  it('prunes split-incompatible edges on unified to split2_tier and enforces maxHops on manual DAG connections', () => {
    const itemA: RelaySourceItem = { kind: 'node', node: RELAY_A }
    const itemB: RelaySourceItem = { kind: 'node', node: RELAY_B }
    const itemC: RelaySourceItem = { kind: 'node', node: RELAY_C }
    let exit = createDefaultChainExit(EXIT_NODE, [])
    exit = {
      ...exit,
      relayPool: addRelaySourceToPool(exit.relayPool, 1, itemA),
    }
    exit = {
      ...exit,
      relayPool: addRelaySourceToPool(exit.relayPool, 1, itemB),
    }
    exit = {
      ...exit,
      relayPool: addRelaySourceToPool(exit.relayPool, 1, itemC),
    }

    const cidA = relayCanvasNodeId(1, itemA)
    const cidB = relayCanvasNodeId(1, itemB)
    const cidC = relayCanvasNodeId(1, itemC)
    exit = connectGraphEdge(exit, { source: cidA, target: cidB }, [exit], SUBS)

    // With default maxHops = 2, extending A -> B with B -> C (3 hops) is blocked
    expect(
      isValidDagConnection({ source: cidB, target: cidC }, exit, [exit], SUBS),
    ).toBe(false)

    // When maxHops is raised to 3, A -> B -> C becomes valid
    const threeHopExit = {
      ...exit,
      relayPool: { ...exit.relayPool, maxHops: 3 },
    }
    expect(
      isValidDagConnection(
        { source: cidB, target: cidC },
        threeHopExit,
        [threeHopExit],
        SUBS,
      ),
    ).toBe(true)

    // In unified mode with conflicting Local -> B and A -> B, B stays Tier 1 and A -> B is pruned
    const conflictExit = connectGraphEdge(
      exit,
      { source: LOCAL_DIRECT_NODE_ID, target: cidB },
      [exit],
      SUBS,
    )
    const split = switchExitTierMode(conflictExit, 'split2_tier', SUBS)
    expect(split.relayPool.tier1Sources).toHaveLength(3)
    expect(split.relayPool.tier2Sources).toHaveLength(0)
    expect(split.manualRoute.edges).toHaveLength(1)
    expect(split.manualRoute.edges[0]?.from).toEqual({ kind: 'local' })
    expect(split.manualRoute.edges[0]?.to).toEqual({
      kind: 'node',
      node: RELAY_B,
    })
  })

  it('enforces maxHops 2..=4, syncs autoMaxHops, and prunes excess-hop edges cleanly', () => {
    const itemA: RelaySourceItem = { kind: 'node', node: RELAY_A }
    const itemB: RelaySourceItem = { kind: 'node', node: RELAY_B }
    const itemC: RelaySourceItem = { kind: 'node', node: RELAY_C }
    let exit = createDefaultChainExit(EXIT_NODE, [])
    exit = {
      ...exit,
      relayPool: {
        ...exit.relayPool,
        tierMode: 'split2_tier',
        tier1Sources: [itemA, itemC],
        tier2Sources: [itemB],
        maxHops: 2,
        autoMaxHops: 2,
      },
    }
    const cidA = relayCanvasNodeId(1, itemA)
    const cidB = relayCanvasNodeId(2, itemB)
    const eid = exitCanvasNodeId(exit.id)
    exit = connectGraphEdge(
      exit,
      { source: LOCAL_DIRECT_NODE_ID, target: cidA },
      [exit],
      SUBS,
    )
    exit = connectGraphEdge(exit, { source: cidA, target: cidB }, [exit], SUBS)
    exit = connectGraphEdge(exit, { source: cidB, target: eid }, [exit], SUBS)

    // setExitMaxHops clamps minimum to 2 without forcing split2_tier -> unified
    const clamped2 = setExitMaxHops(exit, 1)
    expect(clamped2.relayPool.maxHops).toBe(2)
    expect(clamped2.relayPool.tierMode).toBe('split2_tier')
    expect(clamped2.manualRoute.edges).toHaveLength(3)

    // Setting autoMaxHops = 1 keeps maxHops = 2 and existing manual 2-hop edges
    const auto1 = setExitAutoMaxHops(exit, 1)
    expect(auto1.relayPool.autoMaxHops).toBe(1)
    expect(auto1.relayPool.maxHops).toBe(2)
    expect(auto1.manualRoute.edges).toHaveLength(3)

    // Raising autoMaxHops to 3 automatically raises maxHops from 2 -> 3
    const unifiedEmpty = {
      ...exit,
      relayPool: {
        ...exit.relayPool,
        tierMode: 'unified' as const,
        tier1Sources: [itemA, itemB, itemC],
        tier2Sources: [],
      },
      manualRoute: { ...exit.manualRoute, edges: [] },
    }
    const auto3 = setExitAutoMaxHops(unifiedEmpty, 3)
    expect(auto3.relayPool.autoMaxHops).toBe(3)
    expect(auto3.relayPool.maxHops).toBe(3)

    // Wiring A -> B (backup) -> C (priority), then lowering maxHops to 2 clamps autoMaxHops -> 2 and keeps priority edge
    const uCidA = relayCanvasNodeId(1, itemA)
    const uCidB = relayCanvasNodeId(1, itemB)
    const uCidC = relayCanvasNodeId(1, itemC)
    let wired3 = connectGraphEdge(
      auto3,
      { source: uCidA, target: uCidB },
      [auto3],
      SUBS,
      'backup',
    )
    wired3 = connectGraphEdge(
      wired3,
      { source: uCidB, target: uCidC },
      [wired3],
      SUBS,
      'priority',
    )
    const downgraded2 = setExitMaxHops(wired3, 2)
    expect(downgraded2.relayPool.maxHops).toBe(2)
    expect(downgraded2.relayPool.autoMaxHops).toBe(2)
    expect(downgraded2.manualRoute.edges).toHaveLength(1)
    expect(downgraded2.manualRoute.edges[0]?.priority).toBe('priority')
  })
})
