import { RefreshCw, ShieldAlert, Trash2 } from 'lucide-react'

import type { ExitIpCheckResult, ExitTelemetry } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { formatBytes, formatTimeSlotLabel } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useLocaleStore } from '@/stores/localeStore'

interface ExitTelemetrySectionProps {
  saving: boolean
  hasManual: boolean
  exitNodeName?: string
  telemetry: ExitTelemetry | undefined
  perExitUsedBytes: number
  perExitLimitBytes: number
  ipCheck: ExitIpCheckResult | null
  ipCheckError: string | null
  checkingIp: boolean
  onResetManual: () => void
  onCheckIp: () => void
  onDeleteExit: () => void
}

export function ExitTelemetrySection({
  saving,
  hasManual,
  exitNodeName,
  telemetry,
  perExitUsedBytes,
  perExitLimitBytes,
  ipCheck,
  ipCheckError,
  checkingIp,
  onResetManual,
  onCheckIp,
  onDeleteExit,
}: ExitTelemetrySectionProps) {
  const t = useT()
  const locale = useLocaleStore((s) => s.locale)
  const slotLabel = formatTimeSlotLabel(telemetry?.activeTimeSlot, locale)
  const hopText =
    telemetry && telemetry.activeHops.length > 0
      ? telemetry.activeHops.join(' → ')
      : t.inspectorDirectLabel
  const routeSummary = exitNodeName ? `${hopText} → ${exitNodeName}` : hopText

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <span className="font-medium text-foreground">
            {t.telSectionTitle}
          </span>
          {slotLabel && (
            <Badge variant="outline" className="px-1.5 py-0 text-[10px]">
              {slotLabel}
            </Badge>
          )}
        </div>
        {hasManual && (
          <Button
            size="sm"
            variant="ghost"
            disabled={saving}
            onClick={onResetManual}
          >
            {t.telResetManual}
          </Button>
        )}
      </div>

      <div className="min-w-0 rounded-md border border-border bg-muted/40 p-2.5 text-[11px]">
        <div className="mb-1 flex items-baseline justify-between gap-2">
          <span className="shrink-0 text-muted-foreground">
            {t.telActiveRouteLabel}
          </span>
          <span
            className="truncate font-mono text-foreground"
            title={routeSummary}
          >
            {routeSummary}
          </span>
        </div>
        <div className="flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
          <span className="shrink-0 text-muted-foreground">
            {t.telBaselineObservedLabel}
          </span>
          <span className="break-all font-mono text-foreground">
            {telemetry?.baselineExitIp ?? t.telUnpinned} /{' '}
            {telemetry?.observedExitIp ?? '—'}
          </span>
        </div>
        <div className="mt-1 flex items-baseline justify-between gap-2">
          <span className="shrink-0 text-muted-foreground">
            {t.telCurrentRttLabel}
          </span>
          <span className="font-mono text-foreground">
            {telemetry?.lastRttMs != null ? `${telemetry.lastRttMs} ms` : '—'}
          </span>
        </div>
        <div className="mt-1 flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
          <span className="shrink-0 text-muted-foreground">
            {t.telThroughputBudgetLabel}
          </span>
          <span className="font-mono text-foreground">
            {telemetry?.lastThroughputKbps != null
              ? `${(telemetry.lastThroughputKbps / 1024).toFixed(1)} Mbps`
              : '—'}{' '}
            · {formatBytes(perExitUsedBytes)} / {formatBytes(perExitLimitBytes)}
          </span>
        </div>
        {telemetry?.bottleneckHint?.detected && (
          <p className="mt-1.5 flex items-start gap-1 break-words rounded border border-warning/40 bg-warning/10 p-1.5 text-warning-foreground dark:text-warning">
            <ShieldAlert className="mt-0.5 h-3 w-3 shrink-0" />
            <span className="min-w-0 flex-1">
              {telemetry.bottleneckHint.reason}
            </span>
          </p>
        )}
        {telemetry?.message && (
          <p className="mt-1 flex items-start gap-1 break-words text-warning-foreground dark:text-warning">
            <ShieldAlert className="mt-0.5 h-3 w-3 shrink-0" />
            <span className="min-w-0 flex-1">{telemetry.message}</span>
          </p>
        )}
        {ipCheck && (
          <p className="mt-1 break-all font-mono text-primary">
            {t.telMeasuredIpPrefix}
            {ipCheck.observedIp || t.telFailed} ·{' '}
            {!ipCheck.matchesBaseline ? t.telDrift : t.telConsistent}
          </p>
        )}
        {ipCheckError && (
          <p className="mt-1 break-words rounded border border-destructive/30 bg-destructive/10 p-1.5 text-destructive">
            {t.verifyTipPrefix}
            {ipCheckError}
          </p>
        )}
      </div>

      <div className="flex gap-2">
        <Button
          size="sm"
          variant="outline"
          className="flex-1"
          disabled={checkingIp}
          onClick={onCheckIp}
        >
          <RefreshCw className="h-3.5 w-3.5" />
          <span>{checkingIp ? t.telCheckingBtn : t.telVerifyIpBtn}</span>
        </Button>
        <Button
          size="sm"
          variant="destructive"
          disabled={saving}
          onClick={onDeleteExit}
          title={t.telDeleteExitTip}
        >
          <Trash2 className="h-3.5 w-3.5" />
        </Button>
      </div>
    </div>
  )
}
