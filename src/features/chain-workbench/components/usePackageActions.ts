import {
  type NodeChange,
  type OnNodeDrag,
  applyNodeChanges,
} from '@xyflow/react'
import { type DragEvent, useCallback, useState } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  ManualGraphEdge,
  NodeRef,
  RelayPoolConfig,
  SubscriptionSummary,
} from '@/api/chain'
import type { EditingCustomPackage } from '@/features/chain-workbench/CustomPackageDialog'
import {
  type DropZone,
  WORKBENCH_DND_MIME,
  evaluateCanvasDrop,
  resolveZoneFromFlowX,
} from '@/features/chain-workbench/dnd'
import {
  SWIMLANE_COL_WIDTH,
  type WorkbenchNode,
} from '@/features/chain-workbench/layout'
import {
  addRelaySourceToPool,
  snapshotPackageExclusions,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import {
  duplicateRelayPackageInPool,
  moveRelaySourceBetweenTiers,
  upsertCustomPackageInPool,
} from '@/features/chain-workbench/packageMutations'
import { relaySourceKey } from '@/features/chain-workbench/swimlaneItems'

type PoolMutator = (
  updater: (
    pool: RelayPoolConfig,
    sharedEdges: ManualGraphEdge[],
    exits: ChainExit[],
  ) => {
    nextPool: RelayPoolConfig
    nextSharedEdges: ManualGraphEdge[]
    nextExits: ChainExit[]
  },
) => void

interface UsePackageActionsParams {
  relayPool: RelayPoolConfig
  splitMode: boolean
  subscriptions: SubscriptionSummary[]
  customGroups: CustomProxyGroup[]
  dropExcludedSet: ReadonlySet<string>
  nodes: WorkbenchNode[]
  mutateActivePool: PoolMutator
  screenToFlowPosition: (pos: { x: number; y: number }) => {
    x: number
    y: number
  }
  onCreateExit: (node: NodeRef) => void
  setDragZone: (zone: DropZone | null) => void
  setDropNotice: (msg: string | null) => void
}

export function usePackageActions({
  relayPool,
  splitMode,
  subscriptions,
  customGroups,
  dropExcludedSet,
  nodes,
  mutateActivePool,
  screenToFlowPosition,
  onCreateExit,
  setDragZone,
  setDropNotice,
}: UsePackageActionsParams) {
  const [packageDialogOpen, setPackageDialogOpen] = useState(false)
  const [editingPackage, setEditingPackage] =
    useState<EditingCustomPackage | null>(null)
  const [prevLayout, setPrevLayout] = useState(nodes)
  const [flowNodes, setFlowNodes] = useState<WorkbenchNode[]>(nodes)

  if (nodes !== prevLayout) {
    setPrevLayout(nodes)
    const prevById = new Map(flowNodes.map((n) => [n.id, n]))
    setFlowNodes(
      nodes.map((node) => {
        const prev = prevById.get(node.id)
        return prev?.measured ? { ...node, measured: prev.measured } : node
      }),
    )
  }

  const handleOpenNewPackage = useCallback(() => {
    setEditingPackage(null)
    setPackageDialogOpen(true)
  }, [])

  const handleEditCustomPackage = useCallback(
    (tier: 1 | 2, sourceKey: string) => {
      const list = tier === 2 ? relayPool.tier2Sources : relayPool.tier1Sources
      const target = list.find((it) => relaySourceKey(it) === sourceKey)
      if (!target || target.kind !== 'customPackage') return
      setEditingPackage({
        tier,
        sourceKey,
        packageId: target.package_id,
        label: target.label,
        nodes: target.nodes,
      })
      setPackageDialogOpen(true)
    },
    [relayPool],
  )

  const handleClosePackageDialog = useCallback(() => {
    setPackageDialogOpen(false)
  }, [])

  const handleSaveCustomPackage = useCallback(
    (payload: {
      tier: 1 | 2
      sourceKey?: string
      label: string
      nodes: NodeRef[]
    }) => {
      mutateActivePool((pool, sharedEdges, exits) => {
        const nextPool = upsertCustomPackageInPool(pool, payload)
        return {
          nextPool,
          nextSharedEdges: sharedEdges,
          nextExits: syncPoolToBoardExits(nextPool, exits),
        }
      })
    },
    [mutateActivePool],
  )

  const handleDuplicateRelay = useCallback(
    (tier: 1 | 2, sourceKey: string) => {
      mutateActivePool((pool, sharedEdges, exits) => {
        const nextPool = duplicateRelayPackageInPool(pool, tier, sourceKey)
        return {
          nextPool,
          nextSharedEdges: sharedEdges,
          nextExits: syncPoolToBoardExits(nextPool, exits),
        }
      })
    },
    [mutateActivePool],
  )

  const handleMoveRelayTier = useCallback(
    (fromTier: 1 | 2, toTier: 1 | 2, sourceKey: string) => {
      mutateActivePool((pool, sharedEdges, exits) =>
        moveRelaySourceBetweenTiers(
          pool,
          sharedEdges,
          exits,
          fromTier,
          toTier,
          sourceKey,
          subscriptions,
          customGroups,
        ),
      )
    },
    [customGroups, mutateActivePool, subscriptions],
  )

  const handleNodesChange = useCallback(
    (changes: NodeChange<WorkbenchNode>[]) => {
      setFlowNodes((prev) => applyNodeChanges(changes, prev))
    },
    [],
  )

  const handleNodeDrag: OnNodeDrag<WorkbenchNode> = useCallback(
    (_event, node) => {
      if (!splitMode || node.type !== 'relayNode') return
      const centerX = node.position.x + SWIMLANE_COL_WIDTH / 2
      const zone = resolveZoneFromFlowX(centerX, splitMode)
      setDragZone(zone === 'relay2' ? 'relay2' : 'relay1')
    },
    [setDragZone, splitMode],
  )

  const handleNodeDragStop: OnNodeDrag<WorkbenchNode> = useCallback(
    (_event, node) => {
      setDragZone(null)
      const centerX = node.position.x + SWIMLANE_COL_WIDTH / 2
      const zone = resolveZoneFromFlowX(centerX, splitMode)
      const toTier: 1 | 2 | null =
        zone === 'relay1' ? 1 : zone === 'relay2' ? 2 : null
      if (
        splitMode &&
        node.type === 'relayNode' &&
        toTier &&
        toTier !== node.data.tier
      ) {
        handleMoveRelayTier(node.data.tier, toTier, node.data.sourceKey)
        return
      }
      const layoutNode = nodes.find((n) => n.id === node.id)
      if (!layoutNode) return
      setFlowNodes((prev) =>
        prev.map((n) =>
          n.id === node.id
            ? { ...n, position: layoutNode.position, dragging: false }
            : n,
        ),
      )
    },
    [handleMoveRelayTier, nodes, setDragZone, splitMode],
  )

  const handleDragOver = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    event.dataTransfer.dropEffect = 'copy'
    const flowPos = screenToFlowPosition({ x: event.clientX, y: event.clientY })
    setDragZone(resolveZoneFromFlowX(flowPos.x, splitMode))
  }

  const handleDragLeave = (event: DragEvent<HTMLDivElement>) => {
    if (
      !(
        event.relatedTarget instanceof Node &&
        event.currentTarget.contains(event.relatedTarget)
      )
    ) {
      setDragZone(null)
    }
  }

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    setDragZone(null)
    setDropNotice(null)
    const raw =
      event.dataTransfer.getData(WORKBENCH_DND_MIME) ||
      event.dataTransfer.getData('text/plain')
    const flowPos = screenToFlowPosition({ x: event.clientX, y: event.clientY })
    const outcome = evaluateCanvasDrop(raw, flowPos.x, splitMode)
    if (outcome.kind === 'notice') setDropNotice(outcome.message)
    else if (outcome.kind === 'createExit') onCreateExit(outcome.node)
    else if (outcome.kind === 'addRelay') {
      mutateActivePool((pool, sharedEdges, exits) => {
        const nextPool = addRelaySourceToPool(
          pool,
          outcome.tier,
          snapshotPackageExclusions(outcome.item, dropExcludedSet),
        )
        return {
          nextPool,
          nextSharedEdges: sharedEdges,
          nextExits: syncPoolToBoardExits(nextPool, exits),
        }
      })
    }
  }

  return {
    packageDialogOpen,
    editingPackage,
    handleOpenNewPackage,
    handleEditCustomPackage,
    handleClosePackageDialog,
    handleSaveCustomPackage,
    handleDuplicateRelay,
    nodesWithDrag: flowNodes,
    handleNodesChange,
    handleNodeDrag,
    handleNodeDragStop,
    handleDragOver,
    handleDragLeave,
    handleDrop,
  }
}
