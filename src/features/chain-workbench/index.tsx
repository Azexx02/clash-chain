import { ReactFlowProvider } from '@xyflow/react'
import { AlertCircle } from 'lucide-react'
import { useCallback, useState } from 'react'

import type { NodeRef, RelaySourceItem } from '@/api/chain'
import { AssetDrawer } from '@/features/chain-workbench/AssetDrawer'
import { ExitInspector } from '@/features/chain-workbench/ExitInspector'
import {
  addRelaySourceToExit,
  createDefaultChainExit,
  toggleNodeExcludedInCapsule,
} from '@/features/chain-workbench/mutations'
import { ResizeHandle } from '@/features/chain-workbench/ResizeHandle'
import { SwimlaneCanvas } from '@/features/chain-workbench/SwimlaneCanvas'
import { useTopologyStore } from '@/stores/topologyStore'

const DRAWER_WIDTH_KEY = 'clash-chain:workbench-drawer-width'
const INSPECTOR_WIDTH_KEY = 'clash-chain:workbench-inspector-width'

function readStoredWidth(
  key: string,
  fallback: number,
  min: number,
  max: number,
): number {
  try {
    const raw = localStorage.getItem(key)
    const parsed = raw ? Number.parseInt(raw, 10) : Number.NaN
    if (Number.isFinite(parsed)) {
      return Math.min(max, Math.max(min, parsed))
    }
    return fallback
  } catch {
    return fallback
  }
}

function saveStoredWidth(key: string, value: number): void {
  try {
    localStorage.setItem(key, String(Math.round(value)))
  } catch {
    // Ignore storage quota errors in restricted webview contexts.
  }
}

export function ChainWorkbenchFeature() {
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const selectedExitId = useTopologyStore((s) => s.selectedExitId)
  const mutation = useTopologyStore((s) => s.mutation)
  const selectExit = useTopologyStore((s) => s.selectExit)
  const upsertExit = useTopologyStore((s) => s.upsertExit)
  const deleteExit = useTopologyStore((s) => s.deleteExit)
  const togglePause = useTopologyStore((s) => s.togglePause)
  const verifyExitIp = useTopologyStore((s) => s.verifyExitIp)
  const clearMutationError = useTopologyStore((s) => s.clearMutationError)

  const [drawerWidth, setDrawerWidth] = useState(() =>
    readStoredWidth(DRAWER_WIDTH_KEY, 300, 220, 520),
  )
  const [inspectorWidth, setInspectorWidth] = useState(() =>
    readStoredWidth(INSPECTOR_WIDTH_KEY, 304, 250, 460),
  )

  const selectedExit =
    chainExits.find((e) => e.id === selectedExitId) ?? chainExits[0] ?? null

  const handleAddRelay = useCallback(
    (tier: 1 | 2, item: RelaySourceItem) => {
      if (!selectedExit) {
        return
      }
      void upsertExit(addRelaySourceToExit(selectedExit, tier, item))
    },
    [selectedExit, upsertExit],
  )

  const handleCreateExit = useCallback(
    (node: NodeRef) => {
      const created = createDefaultChainExit(node, chainExits)
      void upsertExit(created)
    },
    [chainExits, upsertExit],
  )

  const handleToggleExclude = useCallback(
    (tier: 1 | 2, sourceKey: string, fingerprint: string) => {
      if (!selectedExit) {
        return
      }
      void upsertExit(
        toggleNodeExcludedInCapsule(selectedExit, tier, sourceKey, fingerprint),
      )
    },
    [selectedExit, upsertExit],
  )

  const handleResizeDrawer = useCallback((dx: number) => {
    setDrawerWidth((prev) => {
      const next = Math.min(520, Math.max(220, prev + dx))
      saveStoredWidth(DRAWER_WIDTH_KEY, next)
      return next
    })
  }, [])

  const handleResizeInspector = useCallback((dx: number) => {
    setInspectorWidth((prev) => {
      const next = Math.min(460, Math.max(250, prev - dx))
      saveStoredWidth(INSPECTOR_WIDTH_KEY, next)
      return next
    })
  }, [])

  return (
    <div className="flex h-full w-full flex-col overflow-hidden">
      {mutation.status === 'error' && (
        <div className="flex items-center justify-between gap-2 border-b border-destructive/40 bg-destructive/15 px-4 py-2 text-xs text-destructive">
          <div className="flex items-center gap-2">
            <AlertCircle className="h-4 w-4 shrink-0" />
            <span>拓扑校验 / 保存失败：{mutation.reason}</span>
          </div>
          <button
            type="button"
            className="underline"
            onClick={clearMutationError}
          >
            忽略
          </button>
        </div>
      )}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <AssetDrawer
          width={drawerWidth}
          subscriptions={subscriptions}
          selectedExit={selectedExit}
          onAddRelay={handleAddRelay}
          onCreateExit={handleCreateExit}
          onToggleExclude={handleToggleExclude}
        />

        <ResizeHandle
          ariaLabel="调整左侧资产池宽度"
          onDelta={handleResizeDrawer}
        />

        <ReactFlowProvider>
          <SwimlaneCanvas
            chainExits={chainExits}
            subscriptions={subscriptions}
            selectedExit={selectedExit}
            selectedExitId={selectedExit?.id ?? null}
            onSelectExit={selectExit}
            onUpsertExit={upsertExit}
            onCreateExit={handleCreateExit}
          />
        </ReactFlowProvider>

        <ResizeHandle
          ariaLabel="调整右侧检查器宽度"
          onDelta={handleResizeInspector}
        />

        <ExitInspector
          width={inspectorWidth}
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
