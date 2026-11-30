import { CheckCircle2, Lock, Pause, RefreshCw, ShieldAlert } from 'lucide-react'
import { useState } from 'react'

import type { ChainExit, ExitRuntimeState } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { cn, formatBytes } from '@/lib/utils'
import { useRoutingStore } from '@/stores/routingStore'
import { useExitTelemetry } from '@/stores/telemetryStore'
import { useTopologyStore } from '@/stores/topologyStore'

interface ExitStatusCardProps {
  exit: ChainExit
  selected: boolean
  onSelect: () => void
}

function stateBadge(state: ExitRuntimeState | undefined): {
  label: string
  variant: 'success' | 'warning' | 'destructive' | 'secondary' | 'default'
} {
  if (!state) {
    return { label: '待同步', variant: 'secondary' }
  }
  switch (state.kind) {
    case 'dormant':
      return { label: '休眠（零探测）', variant: 'secondary' }
    case 'coldStart':
      return { label: '冷启动', variant: 'default' }
    case 'autoSteady':
      return { label: '自动稳态', variant: 'success' }
    case 'manualRunning':
      return state.degraded
        ? { label: '手动降级备选', variant: 'warning' }
        : { label: '手动主路径', variant: 'success' }
    case 'paused':
      return { label: '已暂停（零探测）', variant: 'secondary' }
    case 'rebuilding':
      return { label: '重建中', variant: 'default' }
    case 'degradedGuard':
      return { label: 'Guard 逃生接管', variant: 'warning' }
    case 'frozen':
      return { label: '故障冻结', variant: 'destructive' }
  }
}

export function ExitStatusCard({
  exit,
  selected,
  onSelect,
}: ExitStatusCardProps) {
  const telemetry = useExitTelemetry(exit.id)
  const exitUsedBytes = useRoutingStore(
    (s) => s.budget?.perExitUsedBytes[exit.id] ?? 0,
  )
  const verifyExitIp = useTopologyStore((s) => s.verifyExitIp)
  const [checking, setChecking] = useState(false)

  const badge = stateBadge(telemetry?.state)
  const hopsText =
    telemetry && telemetry.activeHops.length > 0
      ? `${telemetry.activeHops.join(' → ')} → ${exit.exitNode.displayName}`
      : `直连候选 / ${exit.exitNode.displayName}`

  const handleVerifyIp = async () => {
    setChecking(true)
    try {
      await verifyExitIp(exit.id)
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

        <p className="truncate text-xs text-muted-foreground">{hopsText}</p>

        <div className="flex items-center justify-between gap-2 pt-1 text-xs">
          <div className="flex flex-wrap items-center gap-2 font-mono text-muted-foreground">
            <span>出口 IP: {telemetry?.observedExitIp ?? '未校验'}</span>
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
            {telemetry && telemetry.shortlist.length > 0 && (
              <span>· 候选 {telemetry.shortlist.length}</span>
            )}
            <span>· 探测消耗 {formatBytes(exitUsedBytes)}</span>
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
            <span>校验 IP</span>
          </Button>
        </div>
      </CardContent>
    </Card>
  )
}
