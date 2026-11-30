import {
  Background,
  type Connection,
  Controls,
  ReactFlow,
  useReactFlow,
} from '@xyflow/react'
import { Lock } from 'lucide-react'
import { type DragEvent, useCallback, useMemo } from 'react'

import type { ChainExit, NodeRef, RelaySourceItem } from '@/api/chain'
import {
  WORKBENCH_DND_MIME,
  type WorkbenchDragPayload,
} from '@/features/chain-workbench/AssetDrawer'
import { RouteEdge } from '@/features/chain-workbench/components/RouteEdge'
import {
  ExitSwimlaneNode,
  LocalDirectNode,
  RelayCapsuleNode,
} from '@/features/chain-workbench/components/SwimlaneNodes'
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

function parseDragPayload(raw: string): WorkbenchDragPayload | null {
  if (!raw) {
    return null
  }
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || !('kind' in parsed)) {
      return null
    }
    const candidate = parsed as WorkbenchDragPayload
    if (
      candidate.kind === 'node' ||
      candidate.kind === 'group' ||
      candidate.kind === 'subscription'
    ) {
      return candidate
    }
    return null
  } catch {
    return null
  }
}

function payloadToRelayItem(
  payload: WorkbenchDragPayload,
): RelaySourceItem | null {
  switch (payload.kind) {
    case 'node':
      return { kind: 'node', node: payload.node }
    case 'group':
      return {
        kind: 'group',
        source_id: payload.sourceId,
        group_name: payload.groupName,
        exclude: [],
      }
    case 'subscription':
      return {
        kind: 'subscription',
        source_id: payload.sourceId,
        label: payload.label,
        exclude: [],
      }
  }
}

interface SwimlaneCanvasProps {
  chainExits: ChainExit[]
  selectedExit: ChainExit | null
  selectedExitId: string | null
  onSelectExit: (exitId: string) => void
  onUpsertExit: (exit: ChainExit) => Promise<boolean>
  onCreateExit: (node: NodeRef) => void
}

export function SwimlaneCanvas({
  chainExits,
  selectedExit,
  selectedExitId,
  onSelectExit,
  onUpsertExit,
  onCreateExit,
}: SwimlaneCanvasProps) {
  const telemetryByExit = useTelemetryStore((s) => s.exits)
  const { screenToFlowPosition } = useReactFlow<WorkbenchNode, WorkbenchEdge>()
  const tierMode = selectedExit?.relayPool.tierMode ?? 'unified'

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
      onSelectExit,
      onPromoteRoute: handlePromoteRoute,
      onDeleteRoute: handleDeleteRoute,
    }),
    [handleRemoveRelay, onSelectExit, handlePromoteRoute, handleDeleteRoute],
  )

  const nodes = useMemo(
    () =>
      computeSwimlaneLayout(chainExits, selectedExitId, tierMode, callbacks),
    [chainExits, selectedExitId, tierMode, callbacks],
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

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    const payload = parseDragPayload(
      event.dataTransfer.getData(WORKBENCH_DND_MIME),
    )
    if (!payload) {
      return
    }
    const flowPos = screenToFlowPosition({ x: event.clientX, y: event.clientY })
    const exitThreshold = tierMode === 'split2_tier' ? 560 : 300
    if (flowPos.x >= exitThreshold && payload.kind === 'node') {
      onCreateExit(payload.node)
      return
    }
    if (!selectedExit) {
      return
    }
    const targetTier: 1 | 2 =
      tierMode === 'split2_tier' && flowPos.x >= 260 ? 2 : 1
    const item = payloadToRelayItem(payload)
    if (item) {
      void onUpsertExit(addRelaySourceToExit(selectedExit, targetTier, item))
    }
  }

  return (
    <div className="relative flex min-w-0 flex-1 flex-col bg-background">
      <div className="flex items-center justify-between border-b border-border bg-card/60 px-4 py-2 text-xs">
        <span className="font-semibold text-foreground">
          {tierMode === 'split2_tier'
            ? '三列分级泳道：1级中继/直连 → 2级中继 → 固定出口'
            : '两列泳道：中继池/直连入口 → 固定出口'}
        </span>
        <span className="text-[11px] text-muted-foreground">
          连线声明手动主备路由；无手工线时自动按实测 RTT 择优
        </span>
      </div>
      <div
        className="relative min-h-0 flex-1"
        onDragOver={(e) => {
          e.preventDefault()
          e.dataTransfer.dropEffect = 'copy'
        }}
        onDrop={handleDrop}
      >
        {chainExits.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center">
            <Lock className="h-8 w-8 text-muted-foreground" />
            <p className="text-sm font-medium text-foreground">
              暂无固定出口链路
            </p>
            <p className="max-w-sm text-xs text-muted-foreground">
              从左侧「机场与节点资产池」拖拽任意落地节点到右侧泳道，或点击锁头按钮创建固定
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
    </div>
  )
}
