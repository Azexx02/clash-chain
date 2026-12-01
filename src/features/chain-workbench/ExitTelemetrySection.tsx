import { RefreshCw, ShieldAlert, Trash2 } from 'lucide-react'

import type { ExitIpCheckResult, ExitTelemetry } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { formatBytes, formatTimeSlotLabel } from '@/lib/utils'

interface ExitTelemetrySectionProps {
  saving: boolean
  hasManual: boolean
  telemetry: ExitTelemetry | undefined
  perExitUsedBytes: number
  perExitLimitBytes: number
  ipCheck: ExitIpCheckResult | null
  checkingIp: boolean
  onResetManual: () => void
  onCheckIp: () => void
  onDeleteExit: () => void
}

export function ExitTelemetrySection({
  saving,
  hasManual,
  telemetry,
  perExitUsedBytes,
  perExitLimitBytes,
  ipCheck,
  checkingIp,
  onResetManual,
  onCheckIp,
  onDeleteExit,
}: ExitTelemetrySectionProps) {
  const slotLabel = formatTimeSlotLabel(telemetry?.activeTimeSlot)

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <span className="font-medium text-foreground">
            路径与出口 IP 状态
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
            清空手动恢复自动
          </Button>
        )}
      </div>

      <div className="rounded-md border border-border bg-muted/40 p-2.5 text-[11px]">
        <div className="flex justify-between gap-2">
          <span className="text-muted-foreground">基线 / 观测 IP</span>
          <span className="font-mono text-foreground">
            {telemetry?.baselineExitIp ?? '未固定'} /{' '}
            {telemetry?.observedExitIp ?? '—'}
          </span>
        </div>
        <div className="mt-1 flex justify-between gap-2">
          <span className="text-muted-foreground">当前延迟 (RTT)</span>
          <span className="font-mono text-foreground">
            {telemetry?.lastRttMs != null ? `${telemetry.lastRttMs} ms` : '—'}
          </span>
        </div>
        <div className="mt-1 flex justify-between gap-2">
          <span className="text-muted-foreground">吞吐 / 今日探测预算</span>
          <span className="font-mono text-foreground">
            {telemetry?.lastThroughputKbps != null
              ? `${(telemetry.lastThroughputKbps / 1024).toFixed(1)} Mbps`
              : '—'}{' '}
            · {formatBytes(perExitUsedBytes)} / {formatBytes(perExitLimitBytes)}
          </span>
        </div>
        {telemetry && telemetry.shortlist.length > 0 && (
          <p className="mt-1 truncate text-muted-foreground">
            短名单 ({telemetry.shortlist.length}):{' '}
            {telemetry.shortlist.join(', ')}
          </p>
        )}
        {telemetry?.bottleneckHint?.detected && (
          <p className="mt-1.5 flex items-start gap-1 rounded border border-warning/40 bg-warning/10 p-1.5 text-warning-foreground dark:text-warning">
            <ShieldAlert className="mt-0.5 h-3 w-3 shrink-0" />
            <span>{telemetry.bottleneckHint.reason}</span>
          </p>
        )}
        {telemetry?.message && (
          <p className="mt-1 flex items-center gap-1 text-warning-foreground dark:text-warning">
            <ShieldAlert className="h-3 w-3 shrink-0" />
            <span>{telemetry.message}</span>
          </p>
        )}
        {ipCheck && (
          <p className="mt-1 font-mono text-primary">
            实测 IP: {ipCheck.observedIp || '失败'} ·{' '}
            {!ipCheck.matchesBaseline ? '发生漂移！' : '一致性校验通过'}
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
          <span>{checkingIp ? '检测中…' : '立即验出出口 IP'}</span>
        </Button>
        <Button
          size="sm"
          variant="destructive"
          disabled={saving}
          onClick={onDeleteExit}
          title="删除此固定出口"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </Button>
      </div>
    </div>
  )
}
