import { ReactFlowProvider } from '@xyflow/react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'

import {
  type NodeRef,
  type RelaySourceItem,
  type WorkbenchBoard,
  setWorkbenchInspectedExit,
} from '@/api/chain'
import { AssetDrawer } from '@/features/chain-workbench/AssetDrawer'
import { ExitInspector } from '@/features/chain-workbench/ExitInspector'
import {
  addRelaySourceToPool,
  createDefaultChainExit,
  snapshotPackageExclusions,
  syncPoolToBoardExits,
} from '@/features/chain-workbench/mutations'
import { ResizeHandle } from '@/features/chain-workbench/ResizeHandle'
import { SwimlaneCanvas } from '@/features/chain-workbench/SwimlaneCanvas'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import {
  createDefaultRelayPool,
  useTopologyStore,
} from '@/stores/topologyStore'

const DRAWER_WIDTH_KEY = 'clash-chain:workbench-drawer-width'
const INSPECTOR_COLLAPSED_KEY = 'clash-chain:workbench-inspector-collapsed'

function readStoredWidth(
  key: string,
  fallback: number,
  min: number,
  max: number,
): number {
  try {
    const raw = localStorage.getItem(key)
    const parsed = raw ? Number.parseInt(raw, 10) : Number.NaN
    if (Number.isFinite(parsed)) return Math.min(max, Math.max(min, parsed))
    return fallback
  } catch {
    return fallback
  }
}

function readStoredBool(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key)
    return raw === null ? fallback : raw === 'true'
  } catch {
    return fallback
  }
}

function saveStoredValue(key: string, value: string): void {
  try {
    localStorage.setItem(key, value)
  } catch {
    // Ignore storage quota errors in restricted webview contexts.
  }
}

export function ChainWorkbenchFeature() {
  const t = useT()
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const customGroups = useTopologyStore((s) => s.customGroups)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const boards = useTopologyStore((s) => s.boards)
  const selectedBoardId = useTopologyStore((s) => s.selectedBoardId)
  const excludedRelayNodes = useTopologyStore((s) => s.excludedRelayNodes)
  const subscriptionExcludedNodes = useTopologyStore(
    (s) => s.subscriptionExcludedNodes,
  )
  const selectedExitId = useTopologyStore((s) => s.selectedExitId)
  const mutation = useTopologyStore((s) => s.mutation)
  const selectBoard = useTopologyStore((s) => s.selectBoard)
  const selectExit = useTopologyStore((s) => s.selectExit)
  const selectBoardAndExit = useTopologyStore((s) => s.selectBoardAndExit)
  const routing = useRoutingStore((s) => s.routing)
  const saveBoards = useTopologyStore((s) => s.saveBoards)
  const upsertExit = useTopologyStore((s) => s.upsertExit)
  const deleteExit = useTopologyStore((s) => s.deleteExit)
  const togglePause = useTopologyStore((s) => s.togglePause)
  const verifyExitIp = useTopologyStore((s) => s.verifyExitIp)
  const toggleExcludedRelayNode = useTopologyStore(
    (s) => s.toggleExcludedRelayNode,
  )
  const restoreAllExcludedRelayNodes = useTopologyStore(
    (s) => s.restoreAllExcludedRelayNodes,
  )

  const [drawerWidth, setDrawerWidth] = useState(() =>
    readStoredWidth(DRAWER_WIDTH_KEY, 300, 220, 520),
  )
  const [inspectorCollapsed, setInspectorCollapsed] = useState(() =>
    readStoredBool(INSPECTOR_COLLAPSED_KEY, false),
  )

  const combinedPoolExcludedSet = useMemo(
    () => new Set([...subscriptionExcludedNodes, ...excludedRelayNodes]),
    [excludedRelayNodes, subscriptionExcludedNodes],
  )

  const activeBoard = useMemo(
    () =>
      boards.find((b) => b.id === selectedBoardId) ??
      boards[0] ?? {
        id: 'default',
        name: t.defaultBoardName,
        relayPool: createDefaultRelayPool(),
        sharedEdges: [],
      },
    [boards, selectedBoardId, t.defaultBoardName],
  )
  const boardIds = useMemo(() => new Set(boards.map((b) => b.id)), [boards])
  const boardExits = useMemo(
    () =>
      chainExits.filter(
        (e) =>
          e.boardId === activeBoard.id ||
          (!boardIds.has(e.boardId) && activeBoard.id === boards[0]?.id),
      ),
    [activeBoard.id, boardIds, boards, chainExits],
  )
  const selectedExit =
    boardExits.find((e) => e.id === selectedExitId) ?? boardExits[0] ?? null

  const didInitHomeExitRef = useRef(false)
  useEffect(() => {
    if (didInitHomeExitRef.current) return
    if (boards.length === 0 || chainExits.length === 0 || !routing) return
    didInitHomeExitRef.current = true
    const homeOutbound =
      routing.mode === 'global'
        ? routing.globalOutbound
        : routing.defaultOutbound
    if (homeOutbound.kind !== 'chainExit') return
    const homeExit = chainExits.find((e) => e.id === homeOutbound.exit_id)
    if (!homeExit) return
    const targetBoardId =
      boards.find((b) => b.id === homeExit.boardId)?.id ?? boards[0]?.id
    if (targetBoardId) {
      selectBoardAndExit(targetBoardId, homeExit.id)
    }
  }, [boards, chainExits, routing, selectBoardAndExit])

  useEffect(() => {
    void setWorkbenchInspectedExit(selectedExit?.id ?? null)
  }, [selectedExit?.id])

  useEffect(() => {
    return () => {
      void setWorkbenchInspectedExit(null)
    }
  }, [])

  const handleAddRelay = useCallback(
    (tier: 1 | 2, item: RelaySourceItem) => {
      const nextPool = addRelaySourceToPool(
        activeBoard.relayPool,
        tier,
        snapshotPackageExclusions(item, combinedPoolExcludedSet),
      )
      const nextBoards = boards.map((b) =>
        b.id === activeBoard.id ? { ...b, relayPool: nextPool } : b,
      )
      const byId = new Map(
        syncPoolToBoardExits(nextPool, boardExits).map((e) => [e.id, e]),
      )
      void saveBoards(
        nextBoards,
        chainExits.map((e) => byId.get(e.id) ?? e),
      )
    },
    [
      activeBoard,
      boardExits,
      boards,
      chainExits,
      combinedPoolExcludedSet,
      saveBoards,
    ],
  )

  const handleCreateExit = useCallback(
    (node: NodeRef) => {
      const created = createDefaultChainExit(
        node,
        chainExits,
        activeBoard.id,
        activeBoard.relayPool,
        activeBoard.sharedEdges,
      )
      void saveBoards(boards, [...chainExits, created]).then((ok) => {
        if (ok) selectExit(created.id)
      })
    },
    [
      activeBoard.id,
      activeBoard.relayPool,
      activeBoard.sharedEdges,
      boards,
      chainExits,
      saveBoards,
      selectExit,
    ],
  )

  const handleCreateBoard = useCallback(() => {
    const idx = boards.length + 1
    const created: WorkbenchBoard = {
      id: `board_${Date.now().toString(36)}`,
      name: `${t.boardNamePrefix} ${idx}`,
      relayPool: createDefaultRelayPool(),
      sharedEdges: [],
    }
    void saveBoards([...boards, created], chainExits).then((ok) => {
      if (ok) selectBoard(created.id)
    })
  }, [boards, chainExits, saveBoards, selectBoard, t.boardNamePrefix])

  const handleRenameBoard = useCallback(
    (boardId: string, nextName: string) => {
      const nextBoards = boards.map((b) =>
        b.id === boardId ? { ...b, name: nextName } : b,
      )
      void saveBoards(nextBoards, chainExits)
    },
    [boards, chainExits, saveBoards],
  )

  const handleDeleteBoard = useCallback(
    (boardId: string) => {
      if (boards.length <= 1) return
      const nextBoards = boards.filter((b) => b.id !== boardId)
      const nextExits = chainExits.filter((e) => e.boardId !== boardId)
      void saveBoards(nextBoards, nextExits).then((ok) => {
        if (ok && selectedBoardId === boardId && nextBoards[0]) {
          selectBoard(nextBoards[0].id)
        }
      })
    },
    [boards, chainExits, saveBoards, selectBoard, selectedBoardId],
  )

  return (
    <div className="flex h-full w-full flex-col overflow-hidden">
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <AssetDrawer
          width={drawerWidth}
          subscriptions={subscriptions}
          relayPool={activeBoard.relayPool}
          subscriptionExcludedNodes={subscriptionExcludedNodes}
          excludedRelayNodes={excludedRelayNodes}
          onAddRelay={handleAddRelay}
          onCreateExit={handleCreateExit}
          onToggleGlobalExclude={toggleExcludedRelayNode}
          onRestoreAllGlobalExcludes={restoreAllExcludedRelayNodes}
        />

        <ResizeHandle
          ariaLabel={t.resizeDrawerAria}
          onDelta={(dx) =>
            setDrawerWidth((prev) => {
              const next = Math.min(520, Math.max(220, prev + dx))
              saveStoredValue(DRAWER_WIDTH_KEY, String(Math.round(next)))
              return next
            })
          }
        />

        <ReactFlowProvider>
          <SwimlaneCanvas
            boards={boards}
            activeBoard={activeBoard}
            allExits={chainExits}
            boardExits={boardExits}
            subscriptions={subscriptions}
            customGroups={customGroups}
            dropExcludedSet={combinedPoolExcludedSet}
            selectedExit={selectedExit}
            selectedExitId={selectedExit?.id ?? null}
            onSelectBoard={selectBoard}
            onCreateBoard={handleCreateBoard}
            onRenameBoard={handleRenameBoard}
            onDeleteBoard={handleDeleteBoard}
            onSelectExit={selectExit}
            onSaveBoards={saveBoards}
            onCreateExit={handleCreateExit}
          />
        </ReactFlowProvider>

        <ExitInspector
          collapsed={inspectorCollapsed}
          onToggleCollapse={() =>
            setInspectorCollapsed((prev) => {
              const next = !prev
              saveStoredValue(INSPECTOR_COLLAPSED_KEY, String(next))
              return next
            })
          }
          exit={selectedExit}
          saving={mutation.status === 'saving'}
          onSaveExit={upsertExit}
          onTogglePause={togglePause}
          onVerifyIp={verifyExitIp}
          onDeleteExit={deleteExit}
        />
      </div>
    </div>
  )
}
