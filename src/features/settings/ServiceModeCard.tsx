import {
  AlertTriangle,
  CheckCircle2,
  Loader2,
  MonitorCog,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Wrench,
  X,
} from 'lucide-react'

import type { RunningMode, ServiceHealthKind } from '@/api/bindings'
import type { ServiceFallbackNotice } from '@/api/service'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import {
  canToggleTun,
  getTunAvailability,
  getTunStatusKey,
} from '@/features/settings/serviceState'
import { type MessageMap, useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { type ServiceActionKind, useServiceStore } from '@/stores/serviceStore'

function modeLabel(mode: RunningMode | undefined, t: MessageMap): string {
  switch (mode) {
    case 'Service':
      return t.serviceModeService
    case 'NotRunning':
      return t.serviceModeNotRunning
    case 'Sidecar':
    case undefined:
      return t.serviceModeSidecar
  }
}

function healthLabel(
  service: ServiceHealthKind | undefined,
  t: MessageMap,
): string {
  switch (service) {
    case 'ready':
      return t.serviceHealthReady
    case 'notInstalled':
      return t.serviceHealthNotInstalled
    case 'versionMismatch':
      return t.serviceHealthVersionMismatch
    case 'unavailable':
      return t.serviceHealthUnavailable
    case 'unknown':
    case undefined:
      return t.serviceHealthUnknown
  }
}

function workingLabel(action: ServiceActionKind, t: MessageMap): string {
  switch (action) {
    case 'install':
      return t.serviceWorkingInstall
    case 'reinstall':
      return t.serviceWorkingReinstall
    case 'repair':
      return t.serviceWorkingRepair
    case 'uninstall':
      return t.serviceWorkingUninstall
    case 'switchToService':
      return t.serviceWorkingSwitch
    case 'continueSidecar':
      return t.serviceDialogContinueSidecar
  }
}

function fallbackText(notice: ServiceFallbackNotice, t: MessageMap): string {
  switch (notice.kind) {
    case 'unavailable':
      return t.serviceFallbackUnavailable
    case 'notAutoStarted':
      return t.serviceFallbackNotAutoStarted
    case 'coreRejected':
      return `${t.serviceFallbackCoreRejectedPrefix}${notice.reason}`
  }
}

function healthBadgeVariant(
  service: ServiceHealthKind | undefined,
): 'default' | 'secondary' | 'destructive' | 'outline' {
  switch (service) {
    case 'ready':
      return 'default'
    case 'unavailable':
    case 'versionMismatch':
      return 'destructive'
    case 'notInstalled':
    case 'unknown':
    case undefined:
      return 'outline'
  }
}

export function ServiceModeCard() {
  const t = useT()
  const verge = useRoutingStore((s) => s.verge)
  const clashInfo = useRoutingStore((s) => s.clashInfo)
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const vergePatching = useRoutingStore((s) => s.vergePatching)
  const patchVerge = useRoutingStore((s) => s.patchVerge)

  const opState = useServiceStore((s) => s.opState)
  const fallbackNotice = useServiceStore((s) => s.fallbackNotice)
  const runServiceInstall = useServiceStore((s) => s.runServiceInstall)
  const switchToServiceMode = useServiceStore((s) => s.switchToServiceMode)
  const runServiceUninstall = useServiceStore((s) => s.runServiceUninstall)
  const dismissFeedback = useServiceStore((s) => s.dismissFeedback)
  const dismissFallbackNotice = useServiceStore((s) => s.dismissFallbackNotice)

  const service = runtimeState?.service
  const mode = runtimeState?.mode
  const serviceWorking =
    opState.status === 'working' || Boolean(runtimeState?.opInFlight)
  const busy = serviceWorking || service === 'unknown' || service === undefined
  const tunAvailability = getTunAvailability(runtimeState, serviceWorking)
  const tunStatus = t[getTunStatusKey(tunAvailability)]
  const tunToggleAllowed = canToggleTun(
    runtimeState,
    serviceWorking || vergePatching,
    Boolean(verge?.enable_tun_mode),
  )

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <MonitorCog className="h-4 w-4 text-primary" />
          <span>{t.settingsInboundTitle}</span>
        </CardTitle>
        <CardDescription>{t.settingsInboundDesc}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-xs">
        <div className="flex items-center justify-between rounded-md border border-border px-3 py-2">
          <span>{t.settingsModePortLabel}</span>
          <Badge variant={mode === 'Service' ? 'default' : 'outline'}>
            {modeLabel(mode, t)} ·{' '}
            {clashInfo?.mixed_port ?? verge?.verge_mixed_port ?? 7897}
          </Badge>
        </div>

        <div className="flex flex-col gap-2 rounded-md border border-border px-3 py-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <ShieldCheck className="h-3.5 w-3.5 text-primary" />
              <span className="font-medium text-foreground">
                {t.settingsServiceLabel}
              </span>
              <Badge variant={healthBadgeVariant(service)}>
                {healthLabel(service, t)}
              </Badge>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {service === 'notInstalled' && (
                <Button
                  size="sm"
                  disabled={busy}
                  onClick={() => void runServiceInstall('install')}
                >
                  {t.serviceInstallBtn}
                </Button>
              )}
              {service === 'ready' && mode !== 'Service' && (
                <Button
                  size="sm"
                  disabled={busy}
                  onClick={() => void switchToServiceMode()}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  <span>{t.serviceSwitchBtn}</span>
                </Button>
              )}
              {service === 'ready' && mode === 'Service' && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={busy}
                  onClick={() => void runServiceInstall('reinstall')}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  <span>{t.serviceReinstallBtn}</span>
                </Button>
              )}
              {service === 'versionMismatch' && (
                <Button
                  size="sm"
                  disabled={busy}
                  onClick={() => void runServiceInstall('reinstall')}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  <span>{t.serviceReinstallBtn}</span>
                </Button>
              )}
              {service === 'unavailable' && (
                <Button
                  size="sm"
                  disabled={busy}
                  onClick={() => void runServiceInstall('repair')}
                >
                  <Wrench className="h-3.5 w-3.5" />
                  <span>{t.serviceRepairBtn}</span>
                </Button>
              )}
              {service !== undefined &&
                service !== 'unknown' &&
                service !== 'notInstalled' && (
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={busy}
                    onClick={() => void runServiceUninstall()}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    <span>{t.serviceUninstallBtn}</span>
                  </Button>
                )}
            </div>
          </div>

          {runtimeState?.serviceUnavailableReason && (
            <p className="break-all text-destructive">
              {runtimeState.serviceUnavailableReason}
            </p>
          )}
        </div>

        {opState.status === 'working' && (
          <div className="flex items-center gap-2 rounded-md border border-border bg-muted/50 px-3 py-2 text-muted-foreground">
            <Loader2 className="h-3.5 w-3.5 animate-spin text-primary" />
            <span>{workingLabel(opState.action, t)}</span>
          </div>
        )}

        {opState.status === 'done' && (
          <div className="flex items-center justify-between gap-2 rounded-md border border-border bg-muted/40 px-3 py-2 text-foreground">
            <div className="flex items-center gap-2">
              <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-success" />
              <span>{opState.message}</span>
            </div>
            <button
              type="button"
              onClick={dismissFeedback}
              className="rounded p-0.5 hover:bg-accent"
              aria-label={t.closeErrorTip}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {(opState.status === 'warning' || opState.status === 'error') && (
          <div
            className={
              opState.status === 'error'
                ? 'flex items-start justify-between gap-2 rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-destructive'
                : 'flex items-start justify-between gap-2 rounded-md border border-warning/40 bg-warning/15 px-3 py-2 text-warning-foreground dark:text-warning'
            }
          >
            <div className="flex items-start gap-2">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span className="break-all">{opState.message}</span>
            </div>
            <button
              type="button"
              onClick={dismissFeedback}
              className="rounded p-0.5 hover:bg-accent"
              aria-label={t.closeErrorTip}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {fallbackNotice !== null && (
          <div className="flex items-start justify-between gap-2 rounded-md border border-warning/40 bg-warning/15 px-3 py-2 text-warning-foreground dark:text-warning">
            <div className="flex items-start gap-2">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span className="break-all">
                {fallbackText(fallbackNotice, t)}
              </span>
            </div>
            <button
              type="button"
              onClick={dismissFallbackNotice}
              className="rounded p-0.5 hover:bg-accent"
              aria-label={t.closeErrorTip}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        <div className="flex items-center justify-between rounded-md border border-border px-3 py-2">
          <span>{t.settingsSysProxyLabel}</span>
          <Switch
            checked={Boolean(verge?.enable_system_proxy)}
            disabled={vergePatching}
            onCheckedChange={(checked) => {
              void patchVerge({ enable_system_proxy: checked })
            }}
          />
        </div>

        <div className="flex flex-col gap-1 rounded-md border border-border px-3 py-2">
          <div className="flex items-center justify-between">
            <span>
              {t.settingsTunLabel} ({tunStatus})
            </span>
            <Switch
              checked={Boolean(verge?.enable_tun_mode)}
              disabled={!tunToggleAllowed}
              onCheckedChange={(checked) => {
                void patchVerge({ enable_tun_mode: checked })
              }}
            />
          </div>
          {tunAvailability !== 'ready' && (
            <span className="text-[11px] text-muted-foreground">
              {tunAvailability === 'needService'
                ? t.settingsTunNeedAdminHint
                : tunAvailability === 'switching'
                  ? t.tunSwitchingDesc
                  : t.tunNeedSwitchDesc}
            </span>
          )}
        </div>
      </CardContent>
    </Card>
  )
}
