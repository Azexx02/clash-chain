import { Check } from 'lucide-react'

import type {
  PathOrigin,
  PathScanEntry,
  ScanProgress,
  ScanStage,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { type MessageMap, useT } from '@/locales/messages'

function originLabel(
  origin: PathOrigin,
  hopsLen: number,
  t: MessageMap,
): string {
  switch (origin) {
    case 'manual_primary':
      return t.scanOriginManualPrimary
    case 'manual_backup':
      return t.scanOriginManualBackup
    case 'auto1_hop':
      return t.scanOriginAuto1Hop
    case 'auto2_hop':
      return hopsLen >= 3
        ? `${t.scanOriginAutoMultiPrefix}${hopsLen}${t.scanOriginAutoMultiSuffix}`
        : t.scanOriginAuto2Hop
    case 'direct':
      return t.scanOriginDirect
  }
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

function stageLabel(stage: ScanStage, t: MessageMap): string {
  switch (stage) {
    case 'precheck':
      return t.scanStage0
    case 'stage1':
      return t.scanStage1
    case 'stage2':
      return t.scanStage2
    case 'verify_ip':
      return t.scanStageVerifyIp
    case 'done':
      return t.scanStageDone
    case 'cancelled':
      return t.scanStageCancelled
  }
}

export function ScanEntryRow({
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
  const t = useT()
  const hopsLabel =
    entry.hops.length > 0 ? entry.hops.join(' → ') : t.localDirectTitle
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
          <Badge variant="outline">
            {originLabel(entry.origin, entry.hops.length, t)}
          </Badge>
          {entry.bridgeBypass && (
            <Badge variant="success">{t.scanBridgeBypass}</Badge>
          )}
          {isRecommended && (
            <Badge variant="default">{t.scanRecommended}</Badge>
          )}
          {entry.prunedReason && (
            <Badge variant="destructive">{entry.prunedReason}</Badge>
          )}
          {entry.throughputError && (
            <Badge variant="warning" title={entry.throughputError}>
              {t.scanThroughputErr}
            </Badge>
          )}
        </div>
        <div className="mt-1 flex flex-wrap gap-3 font-mono text-[11px] text-muted-foreground">
          <span>
            RTT: {entry.rttMs !== null ? `${entry.rttMs}ms` : t.delayTimeout}
          </span>
          <span>
            {t.scanDetourLabel}
            {deltaText}
          </span>
          <span>TTFB: {entry.ttfbMs !== null ? `${entry.ttfbMs}ms` : '—'}</span>
          <span>
            {t.scanThroughputLabel}
            {formatThroughput(entry.throughputKbps)}
          </span>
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
            {applyingObj === entry.objName
              ? t.scanSwitchingBtn
              : t.scanSwitchBtn}
          </span>
        </Button>
      )}
    </div>
  )
}

export function ScanProgressPanel({
  progress,
  cancelling,
}: {
  progress: ScanProgress | null
  cancelling: boolean
}) {
  const t = useT()
  const total = progress?.total ?? 0
  const completed = progress?.completed ?? 0
  const pct =
    total > 0 ? Math.min(100, Math.round((completed / total) * 100)) : 0

  return (
    <div className="flex flex-col gap-1.5 rounded-md border border-border bg-muted/40 p-2.5 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-medium text-foreground">
          {cancelling
            ? t.scanStatusCancelling
            : progress
              ? stageLabel(progress.stage, t)
              : t.scanPreparing}
        </span>
        <div className="flex items-center gap-1.5 font-mono text-[11px] text-muted-foreground">
          {progress && progress.skippedUnreachableRelays > 0 && (
            <Badge variant="outline" className="text-[10px]">
              {t.scanPrunedPrefix}
              {progress.skippedUnreachableRelays}
              {t.scanPrunedSuffix}
            </Badge>
          )}
          <span>{total > 0 ? `${completed}/${total} (${pct}%)` : '…'}</span>
        </div>
      </div>
      <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
        <div
          style={{ width: total > 0 ? `${pct}%` : '25%' }}
          className="h-full rounded-full bg-primary transition-all duration-200"
        />
      </div>
      {progress?.currentLabel && (
        <span className="truncate text-[11px] text-muted-foreground">
          {t.scanCurrentPrefix}
          {progress.currentLabel}
        </span>
      )}
    </div>
  )
}
