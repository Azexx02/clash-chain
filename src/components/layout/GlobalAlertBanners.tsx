import { AlertTriangle, ShieldAlert, X } from 'lucide-react'

import type { NavSection } from '@/components/layout/Sidebar'
import { Button } from '@/components/ui/button'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

const NAV_SECTIONS = new Set<NavSection>([
  'home',
  'workbench',
  'routing',
  'subscriptions',
  'audit',
  'settings',
])

interface GlobalAlertBannersProps {
  onNavigate: (section: NavSection) => void
}

export function GlobalAlertBanners({ onNavigate }: GlobalAlertBannersProps) {
  const t = useT()
  const globalBypassWarning = useRoutingStore((s) => s.globalBypassWarning)
  const alerts = useRoutingStore((s) => s.alerts)
  const actionError = useRoutingStore((s) => s.actionError)
  const switchMode = useRoutingStore((s) => s.switchMode)
  const clearActionError = useRoutingStore((s) => s.clearActionError)
  const mutation = useTopologyStore((s) => s.mutation)
  const clearMutationError = useTopologyStore((s) => s.clearMutationError)
  const selectBoardAndExit = useTopologyStore((s) => s.selectBoardAndExit)

  const criticalAlerts = alerts.filter(
    (a) => a.severity === 'error' || a.severity === 'warning',
  )

  const handleLocate = (
    section: string | null | undefined,
    boardId: string | null | undefined,
    exitId: string | null | undefined,
  ) => {
    if (!section || !NAV_SECTIONS.has(section as NavSection)) return
    if (section === 'workbench') {
      const targetBoard = boardId ?? useTopologyStore.getState().selectedBoardId
      selectBoardAndExit(targetBoard, exitId ?? null)
    }
    onNavigate(section as NavSection)
  }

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

      {criticalAlerts.map((alert) => {
        const isWarn = alert.severity === 'warning'
        const navSection = alert.navSection ?? null
        const boardId = alert.boardId ?? null
        const canLocate =
          navSection !== null && NAV_SECTIONS.has(navSection as NavSection)
        return (
          <div
            key={`${alert.code}:${alert.exitId ?? ''}:${alert.claimId ?? ''}:${alert.message}`}
            className={
              isWarn
                ? 'flex items-center justify-between gap-2 border-b border-warning/40 bg-warning/15 px-4 py-1.5 text-xs text-warning-foreground dark:text-warning'
                : 'flex items-center justify-between gap-2 border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive'
            }
          >
            <div className="flex min-w-0 items-center gap-2">
              {isWarn ? (
                <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
              ) : (
                <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
              )}
              <span className="shrink-0 font-medium">[{alert.code}]</span>
              <span className="truncate">{alert.message}</span>
            </div>
            {canLocate && (
              <Button
                variant="outline"
                size="sm"
                className="h-6 shrink-0 px-2 text-[11px]"
                onClick={() => handleLocate(navSection, boardId, alert.exitId)}
              >
                {t.alertLocateBtn}
              </Button>
            )}
          </div>
        )
      })}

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
