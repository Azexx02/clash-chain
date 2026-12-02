import { AlertTriangle, ShieldAlert, X } from 'lucide-react'

import { Button } from '@/components/ui/button'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

export function GlobalAlertBanners() {
  const t = useT()
  const globalBypassWarning = useRoutingStore((s) => s.globalBypassWarning)
  const alerts = useRoutingStore((s) => s.alerts)
  const actionError = useRoutingStore((s) => s.actionError)
  const switchMode = useRoutingStore((s) => s.switchMode)
  const clearActionError = useRoutingStore((s) => s.clearActionError)
  const mutation = useTopologyStore((s) => s.mutation)
  const clearMutationError = useTopologyStore((s) => s.clearMutationError)

  const criticalAlerts = alerts.filter(
    (a) => a.severity === 'error' || a.severity === 'warning',
  )

  return (
    <div className="flex flex-col">
      {globalBypassWarning !== null && (
        <div className="flex items-center justify-between gap-3 border-b border-warning/40 bg-warning/15 px-4 py-2 text-xs text-warning-foreground dark:text-warning">
          <div className="flex items-center gap-2">
            <AlertTriangle className="h-4 w-4 shrink-0" />
            <span>
              {t.bypassWarningPrefix}
              {globalBypassWarning.bypassedClaimNames.join(', ')}
              {t.bypassWarningMid}
              {globalBypassWarning.activeGlobalLabel}
            </span>
          </div>
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              void switchMode('rule')
            }}
          >
            {t.switchBackRuleMode}
          </Button>
        </div>
      )}

      {criticalAlerts.map((alert) => (
        <div
          key={`${alert.code}:${alert.exitId ?? ''}:${alert.claimId ?? ''}`}
          className="flex items-center gap-2 border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive"
        >
          <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
          <span className="font-medium">[{alert.code}]</span>
          <span>{alert.message}</span>
        </div>
      ))}

      {actionError !== null && (
        <div className="flex items-center justify-between gap-2 border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive">
          <span>
            {t.actionFailedPrefix}
            {actionError}
          </span>
          <button
            type="button"
            onClick={clearActionError}
            className="rounded p-0.5 hover:bg-destructive/20"
            aria-label={t.closeErrorTip}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {mutation.status === 'error' && (
        <div className="flex items-center justify-between gap-2 border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive">
          <span>
            {t.topologyUpdateFailedPrefix}
            {mutation.reason}
          </span>
          <button
            type="button"
            onClick={clearMutationError}
            className="rounded p-0.5 hover:bg-destructive/20"
            aria-label={t.closeErrorTip}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  )
}
