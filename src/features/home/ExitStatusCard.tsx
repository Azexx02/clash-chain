import { CheckCircle2, Lock, Pause, RefreshCw, ShieldAlert } from 'lucide-react'
import { useState } from 'react'

import type { ChainExit, ExitRuntimeState } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { cn, formatBytes, formatTimeSlotLabel } from '@/lib/utils'
import { type MessageMap, useT } from '@/locales/messages'
import { useLocaleStore } from '@/stores/localeStore'
import { useRoutingStore } from '@/stores/routingStore'
import { useExitTelemetry } from '@/stores/telemetryStore'
import { useTopologyStore } from '@/stores/topologyStore'

interface ExitStatusCardProps {
  exit: ChainExit
  selected: boolean
  onSelect: () => void
}

function stateBadge(
  state: ExitRuntimeState | undefined,
  t: MessageMap,
): {
  label: string
  variant: 'success' | 'warning' | 'destructive' | 'secondary' | 'default'
} {
  if (!state) {
    return { label: t.exitStatePending, variant: 'secondary' }
  }
  switch (state.kind) {
    case 'dormant':
      return { label: t.exitStateDormant, variant: 'secondary' }
    case 'coldStart':
      return { label: t.exitStateColdStart, variant: 'default' }
    case 'autoSteady':
      return { label: t.exitStateAutoSteady, variant: 'success' }
    case 'manualRunning':
      return state.degraded
        ? { label: t.exitStateManualDegraded, variant: 'warning' }
        : { label: t.exitStateManualPrimary, variant: 'success' }
    case 'paused':
      return { label: t.exitStatePaused, variant: 'secondary' }
    case 'rebuilding':
      return { label: t.exitStateRebuilding, variant: 'default' }
    case 'degradedGuard':
      return { label: t.exitStateDegradedGuard, variant: 'warning' }
    case 'frozen':
      return { label: t.exitStateFrozen, variant: 'destructive' }
  }
}

export function ExitStatusCard({
  exit,
  selected,
  onSelect,
}: ExitStatusCardProps) {
  const t = useT()
  const locale = useLocaleStore((s) => s.locale)
  const telemetry = useExitTelemetry(exit.id)
  const exitUsedBytes = useRoutingStore(
    (s) => s.budget?.perExitUsedBytes[exit.id] ?? 0,
  )
  const verifyExitIp = useTopologyStore((s) => s.verifyExitIp)
  const [checking, setChecking] = useState(false)
  const [verifyError, setVerifyError] = useState<string | null>(null)

  const badge = stateBadge(telemetry?.state, t)
  const slotLabel = formatTimeSlotLabel(telemetry?.activeTimeSlot, locale)
  const hopsText =
    telemetry && telemetry.activeHops.length > 0
      ? `${telemetry.activeHops.join(' → ')} → ${exit.exitNode.displayName}`
      : `${t.directCandidateSlash}${exit.exitNode.displayName}`

  const handleVerifyIp = async () => {
    setChecking(true)
    setVerifyError(null)
    try {
      const outcome = await verifyExitIp(exit.id)
      if (!outcome.ok) {
        setVerifyError(outcome.error)
      }
    } finally {
      setChecking(false)
    }
  }

  return (
    <Card
      className={cn(
        'cursor-pointer transition-colors',
        selected
          ? 'border-primary ring-1 ring-primary'
          : 'hover:border-primary/50',
      )}
      onClick={onSelect}
    >
      <CardContent className="flex flex-col gap-2.5 p-4">
        <div className="flex items-start justify-between gap-2">
          <div className="flex items-center gap-2">
            <Lock className="h-4 w-4 text-primary" />
            <span className="text-sm font-semibold text-foreground">
              {exit.displayName}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            {slotLabel && (
              <Badge variant="outline" className="text-[10px]">
                {slotLabel}
              </Badge>
            )}
            <Badge variant={badge.variant}>
              {exit.paused && <Pause className="h-3 w-3" />}
              {telemetry?.state.kind === 'frozen' && (
                <ShieldAlert className="h-3 w-3" />
              )}
              {selected && telemetry?.state.kind !== 'frozen' && (
                <CheckCircle2 className="h-3 w-3" />
              )}
              <span>{badge.label}</span>
            </Badge>
          </div>
        </div>

        <p className="truncate text-xs text-muted-foreground">{hopsText}</p>

        {telemetry?.bottleneckHint?.detected && (
          <p className="flex items-center gap-1 truncate rounded bg-warning/10 px-2 py-1 text-[11px] text-warning-foreground dark:text-warning">
            <ShieldAlert className="h-3 w-3 shrink-0" />
            <span className="truncate">{telemetry.bottleneckHint.reason}</span>
          </p>
        )}

        <div className="flex items-center justify-between gap-2 pt-1 text-xs">
          <div className="flex flex-wrap items-center gap-2 font-mono text-muted-foreground">
            <span>
              {t.exitIpPrefix}
              {telemetry?.observedExitIp ?? t.unverified}
            </span>
            {telemetry?.lastRttMs !== null &&
              telemetry?.lastRttMs !== undefined && (
                <span>· {telemetry.lastRttMs} ms</span>
              )}
            {telemetry?.lastThroughputKbps !== null &&
              telemetry?.lastThroughputKbps !== undefined && (
                <span>
                  ·{' '}
                  {telemetry.lastThroughputKbps >= 1024
                    ? `${(telemetry.lastThroughputKbps / 1024).toFixed(1)} Mbps`
                    : `${telemetry.lastThroughputKbps} Kbps`}
                </span>
              )}
            <span>
              {t.probeSpendPrefix}
              {formatBytes(exitUsedBytes)}
            </span>
          </div>
          <Button
            variant="outline"
            size="sm"
            disabled={checking}
            onClick={(event) => {
              event.stopPropagation()
              void handleVerifyIp()
            }}
          >
            <RefreshCw className={cn('h-3 w-3', checking && 'animate-spin')} />
            <span>{t.verifyIpBtn}</span>
          </Button>
        </div>

        {verifyError && (
          <p className="rounded border border-destructive/30 bg-destructive/10 px-2 py-1 text-[11px] text-destructive">
            {t.verifyTipPrefix}
            {verifyError}
          </p>
        )}
      </CardContent>
    </Card>
  )
}
