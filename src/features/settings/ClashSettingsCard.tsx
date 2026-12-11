import { Info, Network, Settings, Sliders } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'

import {
  fetchRuntimeConfig,
  patchClashSettings,
  toggleDnsOverride,
} from '@/api/dashboard'
import { normalizeCommandError } from '@/api/tauri'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import {
  DnsOverrideDialog,
  LanInfoDialog,
} from '@/features/settings/ClashSettingDialogs'
import { PortSettingsDialog } from '@/features/settings/PortSettingsDialog'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

interface ClashSettingsSnapshot {
  allowLan: boolean
  ipv6: boolean
  unifiedDelay: boolean
  logLevel: string
  mixedPort: number
}

const DEFAULT_SETTINGS: ClashSettingsSnapshot = {
  allowLan: false,
  ipv6: false,
  unifiedDelay: true,
  logLevel: 'warning',
  mixedPort: 7897,
}

const LOG_LEVELS = [
  { value: 'silent', label: 'Silent' },
  { value: 'error', label: 'Error' },
  { value: 'warning', label: 'Warn' },
  { value: 'info', label: 'Info' },
  { value: 'debug', label: 'Debug' },
]

export function ClashSettingsCard() {
  const t = useT()
  const verge = useRoutingStore((s) => s.verge)
  const clashInfo = useRoutingStore((s) => s.clashInfo)
  const profiles = useRoutingStore((s) => s.profiles)
  const refreshVerge = useRoutingStore((s) => s.refreshVerge)

  const [cfg, setCfg] = useState<ClashSettingsSnapshot>(DEFAULT_SETTINGS)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [lanOpen, setLanOpen] = useState(false)
  const [dnsOpen, setDnsOpen] = useState(false)
  const [portsOpen, setPortsOpen] = useState(false)

  const loadConfig = useCallback(async () => {
    try {
      const runtime = await fetchRuntimeConfig()
      if (!runtime) return
      setCfg({
        allowLan: runtime['allow-lan'] === true,
        ipv6: runtime.ipv6 === true,
        unifiedDelay: runtime['unified-delay'] !== false,
        logLevel:
          typeof runtime['log-level'] === 'string'
            ? runtime['log-level']
            : 'warning',
        mixedPort:
          typeof runtime['mixed-port'] === 'number'
            ? runtime['mixed-port']
            : (clashInfo?.mixed_port ?? 7897),
      })
    } catch {
      // Fall back to cached clashInfo defaults if core not yet started.
    }
  }, [clashInfo?.mixed_port])

  useEffect(() => {
    void loadConfig()
  }, [loadConfig])

  const currentUid = profiles?.current ?? ''
  const dnsOverrideEnabled =
    (currentUid
      ? verge?.profile_dns_settings?.[currentUid]?.enabled
      : undefined) ?? verge?.enable_dns_settings === true
  const displayedPort =
    verge?.verge_mixed_port ?? clashInfo?.mixed_port ?? cfg.mixedPort

  const updateClashField = async (
    patch: Record<string, boolean | string>,
    optimistic: Partial<ClashSettingsSnapshot>,
  ) => {
    const prev = cfg
    setCfg((cur) => ({ ...cur, ...optimistic }))
    setBusy(true)
    setError(null)
    try {
      await patchClashSettings(patch)
      await refreshVerge()
      await loadConfig()
    } catch (err) {
      setCfg(prev)
      setError(normalizeCommandError(err))
    } finally {
      setBusy(false)
    }
  }

  const handleDnsToggle = async (checked: boolean) => {
    setBusy(true)
    setError(null)
    try {
      await toggleDnsOverride(checked)
      await refreshVerge()
    } catch (err) {
      setError(normalizeCommandError(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            <Sliders className="h-4 w-4 text-primary" />
            <span>{t.clashSettingsTitle}</span>
          </CardTitle>
        </CardHeader>
        <CardContent className="flex flex-col gap-3.5 text-xs">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <span className="font-medium text-foreground">
                {t.clashAllowLan}
              </span>
              <button
                type="button"
                title={t.clashLanInfoTip}
                onClick={() => setLanOpen(true)}
                className="rounded p-1 text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                <Network className="h-3.5 w-3.5" />
              </button>
            </div>
            <Switch
              checked={cfg.allowLan}
              disabled={busy}
              onCheckedChange={(checked) => {
                void updateClashField(
                  { 'allow-lan': checked },
                  { allowLan: checked },
                )
              }}
            />
          </div>

          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <span className="font-medium text-foreground">
                {t.clashDnsOverride}
              </span>
              <button
                type="button"
                title={t.clashDnsConfigTip}
                onClick={() => setDnsOpen(true)}
                className="rounded p-1 text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                <Settings className="h-3.5 w-3.5" />
              </button>
              <span className="text-[11px] text-muted-foreground">
                {dnsOverrideEnabled
                  ? t.clashDnsActiveHint
                  : t.clashDnsBuiltinHint}
              </span>
            </div>
            <Switch
              checked={dnsOverrideEnabled}
              disabled={busy}
              onCheckedChange={(checked) => {
                void handleDnsToggle(checked)
              }}
            />
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="font-medium text-foreground">{t.clashIpv6}</span>
            <Switch
              checked={cfg.ipv6}
              disabled={busy}
              onCheckedChange={(checked) => {
                void updateClashField({ ipv6: checked }, { ipv6: checked })
              }}
            />
          </div>

          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <span className="font-medium text-foreground">
                {t.clashUnifiedDelay}
              </span>
              <span
                title={t.clashUnifiedDelayTip}
                className="text-muted-foreground"
              >
                <Info className="h-3.5 w-3.5" />
              </span>
            </div>
            <Switch
              checked={cfg.unifiedDelay}
              disabled={busy}
              onCheckedChange={(checked) => {
                void updateClashField(
                  { 'unified-delay': checked },
                  { unifiedDelay: checked },
                )
              }}
            />
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="font-medium text-foreground">
              {t.clashLogLevel}
            </span>
            <Select
              value={cfg.logLevel}
              disabled={busy}
              onValueChange={(value) => {
                void updateClashField(
                  { 'log-level': value },
                  { logLevel: value },
                )
              }}
            >
              <SelectTrigger className="h-8 w-28 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {LOG_LEVELS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="font-medium text-foreground">
              {t.clashPortSettings}
            </span>
            <Button
              size="sm"
              variant="outline"
              className="h-8 w-28 justify-start font-mono text-xs"
              onClick={() => setPortsOpen(true)}
            >
              {displayedPort}
            </Button>
          </div>

          {error && (
            <p className="rounded border border-destructive/30 bg-destructive/10 px-2.5 py-1.5 text-destructive">
              {error}
            </p>
          )}
        </CardContent>
      </Card>

      <LanInfoDialog
        open={lanOpen}
        onOpenChange={setLanOpen}
        mixedPort={displayedPort}
      />
      <DnsOverrideDialog open={dnsOpen} onOpenChange={setDnsOpen} />
      <PortSettingsDialog
        open={portsOpen}
        onOpenChange={setPortsOpen}
        onSaved={() => {
          void loadConfig()
        }}
      />
    </>
  )
}
