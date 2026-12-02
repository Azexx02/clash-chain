import { Activity, Gauge, RefreshCw, Square } from 'lucide-react'
import { useEffect, useState } from 'react'

import {
  type ChainExit,
  type ManualScanReport,
  type ScanProgress,
  applyChainExitPath,
  cancelChainScan,
  scanChainExit,
} from '@/api/chain'
import { normalizeCommandError, subscribeScanProgress } from '@/api/tauri'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import {
  ScanEntryRow,
  ScanProgressPanel,
} from '@/features/chain-workbench/ScanEntryRow'
import { formatBytes } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

interface ExitScanDialogProps {
  exit: ChainExit
}

type ScanUiState =
  | { status: 'idle' }
  | { status: 'scanning'; progress: ScanProgress | null }
  | { status: 'cancelling'; progress: ScanProgress | null }
  | { status: 'done'; report: ManualScanReport }
  | { status: 'error'; reason: string; report: ManualScanReport | null }

export function ExitScanDialog({ exit }: ExitScanDialogProps) {
  const t = useT()
  const probe = useRoutingStore((s) => s.probe)
  const applyChainSnapshot = useRoutingStore((s) => s.applyChainSnapshot)

  const [open, setOpen] = useState(false)
  const [uiState, setUiState] = useState<ScanUiState>({ status: 'idle' })
  const [applyingObj, setApplyingObj] = useState<string | null>(null)
  const [applyError, setApplyError] = useState<string | null>(null)

  const maxDownloadKb = probe?.maxDownloadKb ?? 1024
  const estCeilingMb = ((maxDownloadKb * 12) / 1024).toFixed(1)

  useEffect(() => {
    if (!open) {
      return
    }
    let disposed = false
    let unlisten: (() => void) | undefined

    void subscribeScanProgress((progress) => {
      if (progress.exitId !== exit.id) {
        return
      }
      setUiState((prev) => {
        if (prev.status === 'scanning' || prev.status === 'cancelling') {
          return { ...prev, progress }
        }
        return prev
      })
    }).then((fn) => {
      if (disposed) {
        fn()
      } else {
        unlisten = fn
      }
    })

    return () => {
      disposed = true
      unlisten?.()
    }
  }, [open, exit.id])

  const handleStart = async () => {
    setApplyError(null)
    setUiState({ status: 'scanning', progress: null })
    try {
      const report = await scanChainExit(exit.id)
      setUiState({ status: 'done', report })
    } catch (error) {
      setUiState((prev) => ({
        status: 'error',
        reason: normalizeCommandError(error),
        report: prev.status === 'done' ? prev.report : null,
      }))
    }
  }

  const handleCancel = () => {
    setUiState((prev) =>
      prev.status === 'scanning'
        ? { status: 'cancelling', progress: prev.progress }
        : prev,
    )
    void cancelChainScan(exit.id)
  }

  const handleApply = async (pathObj: string) => {
    setApplyingObj(pathObj)
    setApplyError(null)
    try {
      const snap = await applyChainExitPath(exit.id, pathObj)
      applyChainSnapshot(snap)
      setOpen(false)
    } catch (error) {
      setApplyError(normalizeCommandError(error))
    } finally {
      setApplyingObj(null)
    }
  }

  const isRunning =
    uiState.status === 'scanning' || uiState.status === 'cancelling'
  const report =
    uiState.status === 'done' || uiState.status === 'error'
      ? uiState.report
      : null
  const errorMsg =
    applyError ?? (uiState.status === 'error' ? uiState.reason : null)

  const statusText = (() => {
    switch (uiState.status) {
      case 'idle':
        return t.scanStatusIdle
      case 'scanning':
        return t.scanStatusRunning
      case 'cancelling':
        return t.scanStatusCancelling
      case 'done':
        return `${t.scanStatusDonePrefix}${uiState.report.entries.length}${t.scanStatusDoneMid}${formatBytes(uiState.report.totalBytesUsed)}${uiState.report.cancelled ? t.scanStatusCancelledTag : ''}`
      case 'error':
        return t.scanStatusError
    }
  })()

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm" variant="outline" className="w-full">
          <Gauge className="h-3.5 w-3.5" />
          <span>{t.scanOpenBtn}</span>
        </Button>
      </DialogTrigger>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Activity className="h-4 w-4 text-primary" />
            <span>
              {t.scanDialogTitlePrefix}
              {exit.displayName}
            </span>
          </DialogTitle>
          <DialogDescription>
            {t.scanDialogDescPrefix}
            {estCeilingMb}
            {t.scanDialogDescSuffix}
          </DialogDescription>
        </DialogHeader>

        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="text-muted-foreground">{statusText}</span>
          {isRunning ? (
            <Button
              size="sm"
              variant="destructive"
              disabled={uiState.status === 'cancelling'}
              onClick={handleCancel}
            >
              {uiState.status === 'cancelling' ? (
                <RefreshCw className="h-3 w-3 animate-spin" />
              ) : (
                <Square className="h-3 w-3" />
              )}
              <span>
                {uiState.status === 'cancelling'
                  ? t.scanCancellingBtn
                  : t.scanCancelBtn}
              </span>
            </Button>
          ) : (
            <Button
              size="sm"
              onClick={() => {
                void handleStart()
              }}
            >
              {t.scanStartBtn}
            </Button>
          )}
        </div>

        {isRunning && (
          <ScanProgressPanel
            progress={uiState.progress}
            cancelling={uiState.status === 'cancelling'}
          />
        )}

        {errorMsg && (
          <div className="rounded-md border border-destructive/40 bg-destructive/15 px-3 py-2 text-xs text-destructive">
            {t.scanFailPrefix}
            {errorMsg}
          </div>
        )}

        <div className="flex max-h-96 flex-col gap-2 overflow-y-auto pr-1">
          {report?.entries.map((entry) => (
            <ScanEntryRow
              key={entry.pathId}
              entry={entry}
              isRecommended={report.recommendedPathId === entry.pathId}
              applyingObj={applyingObj}
              onApply={(pathObj) => {
                void handleApply(pathObj)
              }}
            />
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}
