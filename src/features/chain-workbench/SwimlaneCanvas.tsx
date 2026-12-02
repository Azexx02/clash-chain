import {
  Background,
  ConnectionMode,
  Controls,
  ReactFlow,
  useReactFlow,
} from '@xyflow/react'
import { Lock } from 'lucide-react'
import { type DragEvent, useMemo, useState } from 'react'

import type {
  ChainExit,
  ManualGraphEdge,
  NodeRef,
  RelayPoolConfig,
  SubscriptionSummary,
  WorkbenchBoard,
} from '@/api/chain'
import { CanvasToolbar } from '@/features/chain-workbench/components/CanvasToolbar'
import { RouteEdge } from '@/features/chain-workbench/components/RouteEdge'
import {
  ExitSwimlaneNode,
  LocalDirectNode,
  PackageGroupBackdropNode,
  PackageMemberNode,
  RelayCapsuleNode,
} from '@/features/chain-workbench/components/SwimlaneNodes'
import { useCanvasActions } from '@/features/chain-workbench/components/useCanvasActions'
import { useEdgeHotkeyEffect } from '@/features/chain-workbench/components/useCanvasBindings'
import {
  type DropZone,
  WORKBENCH_DND_MIME,
  evaluateCanvasDrop,
  resolveZoneFromFlowX,
} from '@/features/chain-workbench/dnd'
import { DropZoneOverlay } from '@/features/chain-workbench/DropZoneOverlay'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  type WorkbenchEdge,
  type WorkbenchNode,
  computeSwimlaneLayout,
} from '@/features/chain-workbench/layout'
import {
  addRelaySourceToPool,
  snapshotPackageExclusions,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import { useT } from '@/locales/messages'
import { useTelemetryStore } from '@/stores/telemetryStore'

const NODE_TYPES = {
  localDirect: LocalDirectNode,
  relayNode: RelayCapsuleNode,
  packageGroup: PackageGroupBackdropNode,
  packageMember: PackageMemberNode,
  exitNode: ExitSwimlaneNode,
} as const

const EDGE_TYPES = { routeEdge: RouteEdge } as const

interface SwimlaneCanvasProps {
  boards: WorkbenchBoard[]
  activeBoard: WorkbenchBoard
  allExits: ChainExit[]
  boardExits: ChainExit[]
  subscriptions: SubscriptionSummary[]
  dropExcludedSet: ReadonlySet<string>
  selectedExit: ChainExit | null
  selectedExitId: string | null
  onSelectBoard: (boardId: string) => void
  onCreateBoard: () => void
  onRenameBoard: (boardId: string, nextName: string) => void
  onDeleteBoard: (boardId: string) => void
  onSelectExit: (exitId: string | null) => void
  onSaveBoards: (
    boards: WorkbenchBoard[],
    exits: ChainExit[],
  ) => Promise<boolean>
  onCreateExit: (node: NodeRef) => void
}

export function SwimlaneCanvas({
  boards,
  activeBoard,
  allExits,
  boardExits,
  subscriptions,
  dropExcludedSet,
  selectedExit,
  selectedExitId,
  onSelectBoard,
  onCreateBoard,
  onRenameBoard,
  onDeleteBoard,
  onSelectExit,
  onSaveBoards,
  onCreateExit,
}: SwimlaneCanvasProps) {
  const t = useT()
  const telemetryByExit = useTelemetryStore((s) => s.exits)
  const { screenToFlowPosition } = useReactFlow()
  const relayPool = activeBoard.relayPool
  const splitMode = relayPool.tierMode === 'split2_tier'

  const [dragZone, setDragZone] = useState<DropZone | null>(null)
  const [dropNotice, setDropNotice] = useState<string | null>(null)

  const {
    expandedCapsules,
    canUndo,
    selectedEdgeId,
    setSelectedEdgeId,
    mutateActivePool,
    handleUndo,
    handleToggleExpand,
    handleRemoveRelay,
    handleRemoveMember,
    handleDeleteEdge,
    handleTogglePriority,
    checkConnection,
    handleConnect,
    bindEdgeHotkeys,
  } = useCanvasActions({
    boards,
    activeBoard,
    allExits,
    boardExits,
    subscriptions,
    selectedExit,
    selectedExitId,
    onSelectExit,
    onCreateBoard,
    onSaveBoards,
  })

  const layoutCallbacks = useMemo(
    () => ({
      onRemoveRelay: handleRemoveRelay,
      onToggleExpand: handleToggleExpand,
      onRemoveMember: handleRemoveMember,
      onSelectExit,
    }),
    [handleRemoveMember, handleRemoveRelay, handleToggleExpand, onSelectExit],
  )

  const { nodes, columnHeight } = useMemo(
    () =>
      computeSwimlaneLayout(
        boardExits,
        selectedExitId,
        relayPool,
        subscriptions,
        layoutCallbacks,
        expandedCapsules,
        undefined,
        t,
      ),
    [
      boardExits,
      selectedExitId,
      relayPool,
      subscriptions,
      layoutCallbacks,
      expandedCapsules,
      t,
    ],
  )

  const selectedTelemetry = selectedExit
    ? (telemetryByExit[selectedExit.id] ?? null)
    : null
  const activeRouteText = selectedExit
    ? `${selectedTelemetry && selectedTelemetry.activeHops.length > 0 ? selectedTelemetry.activeHops.join(' → ') : t.toolbarRouteDirect} → ${selectedExit.exitNode.displayName}`
    : null
  const activeRouteRttMs = selectedTelemetry?.lastRttMs ?? null

  const edges = useMemo(
    () =>
      buildWorkbenchEdges(
        boardExits,
        selectedExitId,
        relayPool,
        selectedTelemetry,
        subscriptions,
        expandedCapsules,
        {
          onDeleteEdge: handleDeleteEdge,
          onTogglePriority: handleTogglePriority,
        },
        undefined,
        t,
      ).map((edge) => ({ ...edge, selected: edge.id === selectedEdgeId })),
    [
      boardExits,
      selectedExitId,
      relayPool,
      selectedTelemetry,
      subscriptions,
      expandedCapsules,
      handleDeleteEdge,
      handleTogglePriority,
      t,
      selectedEdgeId,
    ],
  )

  useEdgeHotkeyEffect(edges, bindEdgeHotkeys)

  const handleDragOver = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    event.dataTransfer.dropEffect = 'copy'
    const flowPos = screenToFlowPosition({ x: event.clientX, y: event.clientY })
    setDragZone(resolveZoneFromFlowX(flowPos.x, splitMode))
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
      mutateActivePool(
        (
          pool: RelayPoolConfig,
          sharedEdges: ManualGraphEdge[],
          exits: ChainExit[],
        ) => {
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
        },
      )
    }
  }

  return (
    <div
      data-ctx="canvas"
      className="relative flex min-w-0 flex-1 select-none flex-col bg-background"
    >
      <CanvasToolbar
        boards={boards}
        selectedBoardId={activeBoard.id}
        splitMode={splitMode}
        canUndo={canUndo}
        activeRouteText={activeRouteText}
        activeRouteRttMs={activeRouteRttMs}
        onSelectBoard={onSelectBoard}
        onCreateBoard={onCreateBoard}
        onRenameBoard={onRenameBoard}
        onDeleteBoard={onDeleteBoard}
        onUndo={handleUndo}
      />
      {dropNotice ? (
        <div className="border-b border-warning/40 bg-warning/15 px-4 py-1.5 text-xs text-warning-foreground dark:text-warning">
          {dropNotice}
        </div>
      ) : null}
      <div
        className="relative min-h-0 flex-1"
        onDragOver={handleDragOver}
        onDragLeave={(e) => {
          if (
            !(
              e.relatedTarget instanceof Node &&
              e.currentTarget.contains(e.relatedTarget)
            )
          ) {
            setDragZone(null)
          }
        }}
        onDrop={handleDrop}
      >
        {boardExits.length === 0 &&
        relayPool.tier1Sources.length === 0 &&
        relayPool.tier2Sources.length === 0 ? (
          <>
            {dragZone !== null ? (
              <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center bg-background/40 p-4">
                <div className="flex h-full w-full items-center justify-center rounded-lg border-2 border-dashed border-primary bg-primary/10 text-xs font-medium text-primary">
                  {t.dropEmptyHintPrefix}
                  {activeBoard.name}
                  {t.dropEmptyHintSuffix}
                </div>
              </div>
            ) : null}
            <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center">
              <Lock className="h-8 w-8 text-muted-foreground" />
              <p className="text-sm font-medium text-foreground">
                {t.boardEmptyTitlePrefix}
                {activeBoard.name}
                {t.boardEmptyTitleSuffix}
              </p>
              <p className="max-w-sm text-xs text-muted-foreground">
                {t.boardEmptyDesc}
              </p>
            </div>
          </>
        ) : (
          <ReactFlow<WorkbenchNode, WorkbenchEdge>
            nodes={nodes}
            edges={edges}
            nodeTypes={NODE_TYPES}
            edgeTypes={EDGE_TYPES}
            connectionMode={ConnectionMode.Loose}
            isValidConnection={checkConnection}
            onConnect={handleConnect}
            onEdgeClick={(_e, edge) =>
              setSelectedEdgeId(edge.data?.deletable ? edge.id : null)
            }
            onNodeClick={() => setSelectedEdgeId(null)}
            onPaneClick={() => setSelectedEdgeId(null)}
            fitView
            fitViewOptions={{ padding: 0.16 }}
            nodesConnectable
            elementsSelectable
            proOptions={{ hideAttribution: true }}
          >
            <DropZoneOverlay
              dragZone={dragZone}
              boardExits={boardExits}
              relayPool={relayPool}
              minHeight={columnHeight}
            />
            <Background gap={20} size={1} />
            <Controls showInteractive={false} />
          </ReactFlow>
        )}
      </div>
    </div>
  )
}
