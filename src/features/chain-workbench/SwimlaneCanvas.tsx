import { Background, type Connection, Controls, ReactFlow } from '@xyflow/react'
import { Lock } from 'lucide-react'
import { type DragEvent, useCallback, useMemo, useState } from 'react'

import type { ChainExit, NodeRef, SubscriptionSummary } from '@/api/chain'
import { CapsuleExcludeDialog } from '@/features/chain-workbench/CapsuleExcludeDialog'
import { RouteEdge } from '@/features/chain-workbench/components/RouteEdge'
import {
  ExitSwimlaneNode,
  LocalDirectNode,
  RelayCapsuleNode,
} from '@/features/chain-workbench/components/SwimlaneNodes'
import {
  type DropZone,
  WORKBENCH_DND_MIME,
  parseDragPayload,
  payloadToRelayItem,
  resolveZoneFromPointer,
} from '@/features/chain-workbench/dnd'
import { DropZoneOverlay } from '@/features/chain-workbench/DropZoneOverlay'
import { buildWorkbenchEdges } from '@/features/chain-workbench/edges'
import {
  type WorkbenchEdge,
  type WorkbenchNode,
  computeSwimlaneLayout,
  isValidDagConnection,
} from '@/features/chain-workbench/layout'
import {
  addRelaySourceToExit,
  connectManualDagEdge,
  promoteManualRoute,
  removeManualRoute,
  removeRelaySourceFromExit,
  updateRelaySourceExclude,
} from '@/features/chain-workbench/mutations'
import { useTelemetryStore } from '@/stores/telemetryStore'

const NODE_TYPES = {
  localDirect: LocalDirectNode,
  relayNode: RelayCapsuleNode,
  exitNode: ExitSwimlaneNode,
} as const

const EDGE_TYPES = {
  routeEdge: RouteEdge,
} as const

interface SwimlaneCanvasProps {
  chainExits: ChainExit[]
  subscriptions: SubscriptionSummary[]
  selectedExit: ChainExit | null
  selectedExitId: string | null
  onSelectExit: (exitId: string) => void
  onUpsertExit: (exit: ChainExit) => Promise<boolean>
  onCreateExit: (node: NodeRef) => void
}

export function SwimlaneCanvas({
  chainExits,
  subscriptions,
  selectedExit,
  selectedExitId,
  onSelectExit,
  onUpsertExit,
  onCreateExit,
}: SwimlaneCanvasProps) {
  const telemetryByExit = useTelemetryStore((s) => s.exits)
  const tierMode = selectedExit?.relayPool.tierMode ?? 'unified'
  const splitMode = tierMode === 'split2_tier'

  const [dragZone, setDragZone] = useState<DropZone | null>(null)
  const [dropNotice, setDropNotice] = useState<string | null>(null)
  const [editingCapsule, setEditingCapsule] = useState<{
    tier: 1 | 2
    sourceKey: string
  } | null>(null)

  const handleRemoveRelay = useCallback(
    (tier: 1 | 2, sourceKey: string) => {
      if (selectedExit) {
        void onUpsertExit(
          removeRelaySourceFromExit(selectedExit, tier, sourceKey),
        )
      }
    },
    [selectedExit, onUpsertExit],
  )

  const handleEditExclude = useCallback((tier: 1 | 2, sourceKey: string) => {
    setEditingCapsule({ tier, sourceKey })
  }, [])

  const handlePromoteRoute = useCallback(
    (routeSlot: string) => {
      if (selectedExit) {
        void onUpsertExit(promoteManualRoute(selectedExit, routeSlot))
      }
    },
    [selectedExit, onUpsertExit],
  )

  const handleDeleteRoute = useCallback(
    (routeSlot: string) => {
      if (selectedExit) {
        void onUpsertExit(removeManualRoute(selectedExit, routeSlot))
      }
    },
    [selectedExit, onUpsertExit],
  )

  const callbacks = useMemo(
    () => ({
      onRemoveRelay: handleRemoveRelay,
      onEditExclude: handleEditExclude,
      onSelectExit,
      onPromoteRoute: handlePromoteRoute,
      onDeleteRoute: handleDeleteRoute,
    }),
    [
      handleRemoveRelay,
      handleEditExclude,
      onSelectExit,
      handlePromoteRoute,
      handleDeleteRoute,
    ],
  )

  const nodes = useMemo(
    () =>
      computeSwimlaneLayout(
        chainExits,
        selectedExitId,
        tierMode,
        callbacks,
        subscriptions,
      ),
    [chainExits, selectedExitId, tierMode, callbacks, subscriptions],
  )

  const edges = useMemo(
    () =>
      buildWorkbenchEdges(
        chainExits,
        selectedExitId,
        telemetryByExit,
        callbacks,
      ),
    [chainExits, selectedExitId, telemetryByExit, callbacks],
  )

  const checkConnection = useCallback(
    (conn: Connection | WorkbenchEdge) =>
      isValidDagConnection(conn.source, conn.target, selectedExit),
    [selectedExit],
  )

  const handleConnect = useCallback(
    (conn: Connection) => {
      if (!selectedExit) {
        return
      }
      const next = connectManualDagEdge(selectedExit, conn.source, conn.target)
      if (next !== selectedExit) {
        void onUpsertExit(next)
      }
    },
    [selectedExit, onUpsertExit],
  )

  const handleDragOver = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    event.dataTransfer.dropEffect = 'copy'
    const rect = event.currentTarget.getBoundingClientRect()
    const zone = resolveZoneFromPointer(
      event.clientX,
      rect,
      chainExits.length > 0,
      splitMode,
    )
    setDragZone(zone)
  }

  const handleDragLeave = (event: DragEvent<HTMLDivElement>) => {
    const related = event.relatedTarget
    if (related instanceof Node && event.currentTarget.contains(related)) {
      return
    }
    setDragZone(null)
  }

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    setDragZone(null)
    setDropNotice(null)

    const raw =
      event.dataTransfer.getData(WORKBENCH_DND_MIME) ||
      event.dataTransfer.getData('text/plain')
    const payload = parseDragPayload(raw)
    if (!payload) {
      return
    }

    const rect = event.currentTarget.getBoundingClientRect()
    const zone = resolveZoneFromPointer(
      event.clientX,
      rect,
      chainExits.length > 0,
      splitMode,
    )

    if (zone === 'exit') {
      if (payload.kind !== 'node') {
        setDropNotice('只有单个物理节点可作为固定出口；订阅/分组包请放入中继区')
        return
      }
      onCreateExit(payload.node)
      return
    }

    if (!selectedExit) {
      setDropNotice('请先拖入单个物理节点创建固定出口')
      return
    }
    const targetTier: 1 | 2 = zone === 'relay2' && splitMode ? 2 : 1
    const item = payloadToRelayItem(payload)
    if (item) {
      void onUpsertExit(addRelaySourceToExit(selectedExit, targetTier, item))
    }
  }

  return (
    <div className="relative flex min-w-0 flex-1 flex-col bg-background">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-card/60 px-4 py-2 text-xs">
        <span className="font-semibold text-foreground">
          {splitMode
            ? '四列泳道：本机入口 → 1级中继 → 2级中继 → 固定出口'
            : '三列泳道：本机入口 → 中继池 → 固定出口'}
        </span>
        <span className="text-[11px] text-muted-foreground">
          拖入左侧节点或胶囊；无手工连线时自动按实测 RTT/吞吐择优
        </span>
      </div>

      {dropNotice && (
        <div className="border-b border-warning/40 bg-warning/15 px-4 py-1.5 text-xs text-warning-foreground dark:text-warning">
          {dropNotice}
        </div>
      )}

      <div
        className="relative min-h-0 flex-1"
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
      >
        <DropZoneOverlay
          dragZone={dragZone}
          hasExits={chainExits.length > 0}
          splitMode={splitMode}
        />

        {chainExits.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center">
            <Lock className="h-8 w-8 text-muted-foreground" />
            <p className="text-sm font-medium text-foreground">
              暂无固定出口链路
            </p>
            <p className="max-w-sm text-xs text-muted-foreground">
              从左侧「机场与节点资产池」拖拽任意物理节点到此画布，或点击节点旁的锁头按钮创建首个固定
              IP 出口。
            </p>
          </div>
        ) : (
          <ReactFlow<WorkbenchNode, WorkbenchEdge>
            nodes={nodes}
            edges={edges}
            nodeTypes={NODE_TYPES}
            edgeTypes={EDGE_TYPES}
            isValidConnection={checkConnection}
            onConnect={handleConnect}
            fitView
            fitViewOptions={{ padding: 0.2 }}
            nodesConnectable
            elementsSelectable
            proOptions={{ hideAttribution: true }}
          >
            <Background gap={20} size={1} />
            <Controls showInteractive={false} />
          </ReactFlow>
        )}
      </div>

      <CapsuleExcludeDialog
        open={editingCapsule !== null}
        onOpenChange={(open) => {
          if (!open) {
            setEditingCapsule(null)
          }
        }}
        exit={selectedExit}
        tier={editingCapsule?.tier ?? 1}
        sourceKey={editingCapsule?.sourceKey ?? ''}
        subscriptions={subscriptions}
        onSaveExclude={(tier, sourceKey, nextExclude) => {
          if (selectedExit) {
            void onUpsertExit(
              updateRelaySourceExclude(
                selectedExit,
                tier,
                sourceKey,
                nextExclude,
              ),
            )
          }
        }}
      />
    </div>
  )
}
