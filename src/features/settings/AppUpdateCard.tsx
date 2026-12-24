import {
  ArrowUpCircle,
  CheckCircle2,
  Download,
  ExternalLink,
  RefreshCw,
  RotateCw,
} from 'lucide-react'
import { useEffect, useState } from 'react'

import { normalizeCommandError } from '@/api/tauri'
import {
  type AppUpdateInfo,
  cancelUpdateDownload,
  checkAppUpdate,
  fetchAppVersion,
  installAppUpdate,
  openReleaseUrl,
  restartApp,
} from '@/api/updater'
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
import { formatBytes } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

type UpdateState =
  | { status: 'idle' }
  | { status: 'checking' }
  | { status: 'up_to_date' }
  | { status: 'available'; info: AppUpdateInfo }
  | {
      status: 'downloading'
      info: AppUpdateInfo
      downloaded: number
      total: number | null
      installing: boolean
    }
  | { status: 'installed'; version: string }
  | { status: 'message'; text: string }
  | { status: 'error'; reason: string }

export function AppUpdateCard() {
  const t = useT()
  const verge = useRoutingStore((s) => s.verge)
  const vergePatching = useRoutingStore((s) => s.vergePatching)
  const patchVerge = useRoutingStore((s) => s.patchVerge)

  const [currentVersion, setCurrentVersion] = useState<string>('')
  const [state, setState] = useState<UpdateState>({ status: 'idle' })

  useEffect(() => {
    void fetchAppVersion()
      .then((ver) => setCurrentVersion(ver))
      .catch(() => null)
  }, [])

  const handleCheck = async () => {
    setState({ status: 'checking' })
    try {
      const info = await checkAppUpdate()
      setCurrentVersion(info.currentVersion)
      setState(
        info.hasUpdate
          ? { status: 'available', info }
          : { status: 'up_to_date' },
      )
    } catch (err) {
      setState({ status: 'error', reason: normalizeCommandError(err) })
    }
  }

  const handleInstall = async (info: AppUpdateInfo) => {
    if (!info.canInAppInstall) {
      try {
        await openReleaseUrl(info.releaseUrl)
      } catch (err) {
        setState({ status: 'error', reason: normalizeCommandError(err) })
      }
      return
    }
    setState({
      status: 'downloading',
      info,
      downloaded: 0,
      total: null,
      installing: false,
    })
    try {
      const outcome = await installAppUpdate(info.latestVersion, (evt) => {
        if (evt.event === 'Started') {
          setState((prev) =>
            prev.status === 'downloading'
              ? {
                  ...prev,
                  downloaded: 0,
                  total: evt.data.contentLength ?? null,
                }
              : prev,
          )
        } else if (evt.event === 'Progress') {
          setState((prev) =>
            prev.status === 'downloading'
              ? { ...prev, downloaded: prev.downloaded + evt.data.chunkLength }
              : prev,
          )
        } else if (evt.event === 'Installing') {
          setState((prev) =>
            prev.status === 'downloading'
              ? { ...prev, installing: true }
              : prev,
          )
        }
      })
      if (outcome === 'installed') {
        setState({ status: 'installed', version: info.latestVersion })
      } else if (outcome === 'cancelled') {
        setState({ status: 'message', text: t.updateCancelled })
      } else {
        setState({ status: 'message', text: t.updateChanged })
      }
    } catch (err) {
      setState({ status: 'error', reason: normalizeCommandError(err) })
    }
  }

  const busy = state.status === 'checking' || state.status === 'downloading'
  const progressPct =
    state.status === 'downloading' && state.total && state.total > 0
      ? Math.min(100, Math.round((state.downloaded / state.total) * 100))
      : null

  return (
    <Card>
      <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
        <div>
          <CardTitle className="flex items-center gap-2">
            <ArrowUpCircle className="h-4 w-4 text-primary" />
            <span>{t.updateCardTitle}</span>
            {currentVersion && (
              <Badge variant="outline" className="font-mono text-[11px]">
                v{currentVersion}
              </Badge>
            )}
          </CardTitle>
          <CardDescription>{t.updateCardDesc}</CardDescription>
        </div>
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => {
            void handleCheck()
          }}
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${state.status === 'checking' ? 'animate-spin' : ''}`}
          />
          <span>
            {state.status === 'checking' ? t.updateChecking : t.updateCheckBtn}
          </span>
        </Button>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-xs">
        <div className="flex items-center justify-between gap-2">
          <span className="font-medium text-foreground">
            {t.updateAutoCheckLabel}
          </span>
          <Switch
            checked={verge?.auto_check_update !== false}
            disabled={vergePatching}
            onCheckedChange={(checked) => {
              void patchVerge({ auto_check_update: checked })
            }}
          />
        </div>

        {state.status === 'up_to_date' && (
          <div className="flex items-center gap-2 rounded-md border border-border bg-muted/40 px-3 py-2 text-foreground">
            <CheckCircle2 className="h-4 w-4 text-success" />
            <span>{t.updateUpToDate}</span>
          </div>
        )}

        {state.status === 'message' && (
          <div className="rounded-md border border-border bg-muted/40 px-3 py-2 text-muted-foreground">
            {state.text}
          </div>
        )}

        {state.status === 'error' && (
          <div className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-destructive">
            {t.updateFailedPrefix}
            {state.reason}
          </div>
        )}

        {state.status === 'available' && (
          <div className="flex flex-col gap-2 rounded-md border border-primary/40 bg-primary/5 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 font-medium text-foreground">
                <span>
                  {t.updateAvailablePrefix}
                  {state.info.latestVersion}
                </span>
                <Badge variant="default">New</Badge>
              </div>
              <Button
                size="sm"
                onClick={() => {
                  void handleInstall(state.info)
                }}
              >
                {state.info.canInAppInstall ? (
                  <Download className="h-3.5 w-3.5" />
                ) : (
                  <ExternalLink className="h-3.5 w-3.5" />
                )}
                <span>
                  {state.info.canInAppInstall
                    ? t.updateInstallNowBtn
                    : t.updateOpenReleaseBtn}
                </span>
              </Button>
            </div>
            {state.info.notes && (
              <div className="max-h-32 overflow-auto whitespace-pre-wrap rounded border border-border bg-background/70 p-2 text-[11px] text-muted-foreground">
                {state.info.notes}
              </div>
            )}
          </div>
        )}

        {state.status === 'downloading' && (
          <div className="flex flex-col gap-2 rounded-md border border-border bg-muted/40 p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="font-medium text-foreground">
                {state.installing ? t.updateInstalling : t.updateDownloading}
              </span>
              <div className="flex items-center gap-2">
                <span className="font-mono text-[11px] text-muted-foreground">
                  {formatBytes(state.downloaded)}
                  {state.total ? ` / ${formatBytes(state.total)}` : ''}
                </span>
                {!state.installing && (
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      void cancelUpdateDownload()
                    }}
                  >
                    {t.updateCancelBtn}
                  </Button>
                )}
              </div>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
              <div
                className="h-full rounded-full bg-primary transition-all"
                style={{ width: `${progressPct ?? 100}%` }}
              />
            </div>
          </div>
        )}

        {state.status === 'installed' && (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-success/40 bg-success/10 px-3 py-2 text-foreground">
            <span>{t.updateInstalled}</span>
            <Button
              size="sm"
              onClick={() => {
                void restartApp()
              }}
            >
              <RotateCw className="h-3.5 w-3.5" />
              <span>{t.updateRestartBtn}</span>
            </Button>
          </div>
        )}
      </CardContent>
    </Card>
  )
}
