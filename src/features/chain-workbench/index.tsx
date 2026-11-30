import { ReactFlowProvider } from '@xyflow/react'
import { AlertCircle } from 'lucide-react'
import { useCallback } from 'react'

import type { NodeRef, RelaySourceItem } from '@/api/chain'
import { AssetDrawer } from '@/features/chain-workbench/AssetDrawer'
import { ExitInspector } from '@/features/chain-workbench/ExitInspector'
import {
  addRelaySourceToExit,
  createDefaultChainExit,
} from '@/features/chain-workbench/mutations'
import { SwimlaneCanvas } from '@/features/chain-workbench/SwimlaneCanvas'
import { useTopologyStore } from '@/stores/topologyStore'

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
          subscriptions={subscriptions}
          selectedExit={selectedExit}
          onAddRelay={handleAddRelay}
          onCreateExit={handleCreateExit}
        />

        <ReactFlowProvider>
          <SwimlaneCanvas
            chainExits={chainExits}
            selectedExit={selectedExit}
            selectedExitId={selectedExit?.id ?? null}
            onSelectExit={selectExit}
            onUpsertExit={upsertExit}
            onCreateExit={handleCreateExit}
          />
        </ReactFlowProvider>

        <ExitInspector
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
