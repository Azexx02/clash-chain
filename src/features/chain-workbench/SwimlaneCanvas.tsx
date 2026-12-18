import {
  Background,
  ConnectionMode,
  Controls,
  ReactFlow,
  useReactFlow,
} from '@xyflow/react'
import { useMemo, useState } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  NodeRef,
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
import {
  useEdgeHotkeyEffect,
  useWorkbenchContextEvents,
} from '@/features/chain-workbench/components/useCanvasBindings'
import { usePackageActions } from '@/features/chain-workbench/components/usePackageActions'
import { CustomPackageDialog } from '@/features/chain-workbench/CustomPackageDialog'
import type { DropZone } from '@/features/chain-workbench/dnd'
import {
  BoardEmptyState,
  DropZoneOverlay,
} from '@/features/chain-workbench/DropZoneOverlay'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  type WorkbenchEdge,
  type WorkbenchNode,
  computeSwimlaneLayout,
} from '@/features/chain-workbench/layout'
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
const MIDDLE_MOUSE_PAN: number[] = [1]

interface SwimlaneCanvasProps {
  boards: WorkbenchBoard[]
  activeBoard: WorkbenchBoard
  allExits: ChainExit[]
  boardExits: ChainExit[]
  subscriptions: SubscriptionSummary[]
  customGroups: CustomProxyGroup[]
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
  customGroups,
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
    handleCollapseAll,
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
    customGroups,
    selectedExit,
    selectedExitId,
    onSelectExit,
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
        customGroups,
      ),
    [
      boardExits,
      customGroups,
      expandedCapsules,
      layoutCallbacks,
      relayPool,
      selectedExitId,
      subscriptions,
      t,
    ],
  )

  const {
    packageDialogOpen,
    editingPackage,
    handleOpenNewPackage,
    handleEditCustomPackage,
    handleClosePackageDialog,
    handleSaveCustomPackage,
    handleDuplicateRelay,
    nodesWithDrag,
    handleNodesChange,
    handleNodeDrag,
    handleNodeDragStop,
    handleDragOver,
    handleDragLeave,
    handleDrop,
  } = usePackageActions({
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
  })

  useWorkbenchContextEvents({
    selectedExit,
    boardExits,
    onUndo: handleUndo,
    onCollapseAll: handleCollapseAll,
    onCreateBoard,
    onToggleExpand: handleToggleExpand,
    onRemoveRelay: handleRemoveRelay,
    onDuplicateRelay: handleDuplicateRelay,
    onEditCustomPackage: handleEditCustomPackage,
    onNewCustomPackage: handleOpenNewPackage,
    onDeleteEdge: handleDeleteEdge,
    onTogglePriority: handleTogglePriority,
  })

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
        customGroups,
      ).map((edge) => ({ ...edge, selected: edge.id === selectedEdgeId })),
    [
      boardExits,
      customGroups,
      expandedCapsules,
      handleDeleteEdge,
      handleTogglePriority,
      relayPool,
      selectedEdgeId,
      selectedExitId,
      selectedTelemetry,
      subscriptions,
      t,
    ],
  )

  useEdgeHotkeyEffect(edges, bindEdgeHotkeys)

  return (
    <div
      data-ctx="canvas"
      className="relative flex min-w-0 flex-1 select-none flex-col bg-background"
    >
      <CanvasToolbar
        boards={boards}
        selectedBoardId={activeBoard.id}
        canUndo={canUndo}
        activeRouteText={activeRouteText}
        activeRouteRttMs={activeRouteRttMs}
        onSelectBoard={onSelectBoard}
        onCreateBoard={onCreateBoard}
        onCreatePackage={handleOpenNewPackage}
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
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
      >
        {boardExits.length === 0 &&
        relayPool.tier1Sources.length === 0 &&
        relayPool.tier2Sources.length === 0 ? (
          <BoardEmptyState
            boardName={activeBoard.name}
            dragging={dragZone !== null}
          />
        ) : (
          <ReactFlow<WorkbenchNode, WorkbenchEdge>
            nodes={nodesWithDrag}
            edges={edges}
            nodeTypes={NODE_TYPES}
            edgeTypes={EDGE_TYPES}
            connectionMode={ConnectionMode.Loose}
            panOnDrag={MIDDLE_MOUSE_PAN}
            isValidConnection={checkConnection}
            onConnect={handleConnect}
            onNodesChange={handleNodesChange}
            onNodeDrag={handleNodeDrag}
            onNodeDragStop={handleNodeDragStop}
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
      <CustomPackageDialog
        open={packageDialogOpen}
        splitMode={splitMode}
        initialTier={1}
        editing={editingPackage}
        subscriptions={subscriptions}
        excludedTokens={dropExcludedSet}
        onClose={handleClosePackageDialog}
        onSave={handleSaveCustomPackage}
      />
    </div>
  )
}
