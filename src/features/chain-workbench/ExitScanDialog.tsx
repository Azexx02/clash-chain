import { Activity, Check, Gauge, Square } from 'lucide-react'
import { useState } from 'react'

import {
  type ChainExit,
  type ManualScanReport,
  type PathScanEntry,
  applyChainExitPath,
  cancelChainScan,
  scanChainExit,
} from '@/api/chain'
import { normalizeCommandError } from '@/api/tauri'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { formatBytes } from '@/lib/utils'
import { useRoutingStore } from '@/stores/routingStore'

interface ExitScanDialogProps {
  exit: ChainExit
}

function formatThroughput(kbps: number | null): string {
  if (kbps === null) {
    return '—'
  }
  if (kbps >= 1024) {
    return `${(kbps / 1024).toFixed(1)} Mbps`
  }
  return `${kbps} Kbps`
}

function ScanEntryRow({
  entry,
  isRecommended,
  applyingObj,
  onApply,
}: {
  entry: PathScanEntry
  isRecommended: boolean
  applyingObj: string | null
  onApply: (pathObj: string) => void
}) {
  const hopsLabel =
    entry.hops.length > 0 ? entry.hops.join(' → ') : '本机直连 (0跳)'
  const deltaText =
    entry.detourMs !== null
      ? `${entry.detourMs >= 0 ? '+' : ''}${entry.detourMs} ms`
      : '—'

  return (
    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-background/60 p-2.5 text-xs">
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="truncate font-medium text-foreground">
            {hopsLabel}
          </span>
          <Badge variant="outline">{entry.origin}</Badge>
          {entry.bridgeBypass && <Badge variant="success">桥接绕通</Badge>}
          {isRecommended && <Badge variant="default">综合推荐</Badge>}
          {entry.prunedReason && (
            <Badge variant="destructive">{entry.prunedReason}</Badge>
          )}
        </div>
        <div className="mt-1 flex flex-wrap gap-3 font-mono text-[11px] text-muted-foreground">
          <span>RTT: {entry.rttMs !== null ? `${entry.rttMs}ms` : '超时'}</span>
          <span>Δ绕路: {deltaText}</span>
          <span>TTFB: {entry.ttfbMs !== null ? `${entry.ttfbMs}ms` : '—'}</span>
          <span>吞吐: {formatThroughput(entry.throughputKbps)}</span>
          {entry.observedExitIp && <span>IP: {entry.observedExitIp}</span>}
        </div>
      </div>

      {!entry.prunedReason && entry.rttMs !== null && (
        <Button
          size="sm"
          variant={isRecommended ? 'default' : 'outline'}
          disabled={applyingObj !== null}
          onClick={() => onApply(entry.objName)}
        >
          <Check className="h-3.5 w-3.5" />
          <span>
            {applyingObj === entry.objName ? '切换中…' : '切换至此路径'}
          </span>
        </Button>
      )}
    </div>
  )
}

export function ExitScanDialog({ exit }: ExitScanDialogProps) {
  const probe = useRoutingStore((s) => s.probe)
  const applyChainSnapshot = useRoutingStore((s) => s.applyChainSnapshot)

  const [open, setOpen] = useState(false)
  const [scanning, setScanning] = useState(false)
  const [report, setReport] = useState<ManualScanReport | null>(null)
  const [applyingObj, setApplyingObj] = useState<string | null>(null)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)

  const maxDownloadKb = probe?.maxDownloadKb ?? 1024
  const estCeilingMb = ((maxDownloadKb * 12) / 1024).toFixed(1)

  const handleStart = async () => {
    setScanning(true)
    setErrorMsg(null)
    try {
      const res = await scanChainExit(exit.id)
      setReport(res)
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    } finally {
      setScanning(false)
    }
  }

  const handleCancel = () => {
    void cancelChainScan(exit.id)
  }

  const handleApply = async (pathObj: string) => {
    setApplyingObj(pathObj)
    setErrorMsg(null)
    try {
      const snap = await applyChainExitPath(exit.id, pathObj)
      applyChainSnapshot(snap)
      setOpen(false)
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    } finally {
      setApplyingObj(null)
    }
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm" variant="outline" className="w-full">
          <Gauge className="h-3.5 w-3.5" />
          <span>两阶段漏斗全链路扫描</span>
        </Button>
      </DialogTrigger>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Activity className="h-4 w-4 text-primary" />
            <span>两阶段漏斗扫描 · {exit.displayName}</span>
          </DialogTitle>
          <DialogDescription>
            第 1 阶段全量 204 初筛与绕路增量（Δdetour）剪枝；第 2 阶段对存活 Top
            12 剔除 TTFB 测真实吞吐（独立手动配额，预估上限 {estCeilingMb}{' '}
            MB，不扣减每日后台预算）。
          </DialogDescription>
        </DialogHeader>

        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="text-muted-foreground">
            {report
              ? `共评估 ${report.entries.length} 条路径 · 实耗流量 ${formatBytes(report.totalBytesUsed)}${report.cancelled ? ' (已取消)' : ''}`
              : '点击开始执行在线端到端链路漏斗评估'}
          </span>
          {scanning ? (
            <Button size="sm" variant="destructive" onClick={handleCancel}>
              <Square className="h-3 w-3" />
              <span>取消扫描</span>
            </Button>
          ) : (
            <Button
              size="sm"
              onClick={() => {
                void handleStart()
              }}
            >
              开始两阶段扫描
            </Button>
          )}
        </div>

        {errorMsg && (
          <div className="rounded-md border border-destructive/40 bg-destructive/15 px-3 py-2 text-xs text-destructive">
            扫描或切换失败：{errorMsg}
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
