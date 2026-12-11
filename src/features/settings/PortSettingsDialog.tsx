import { useEffect, useState } from 'react'

import { type ProxyPortSettings, saveProxyPorts } from '@/api/dashboard'
import { normalizeCommandError } from '@/api/tauri'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

export function PortSettingsDialog({
  open,
  onOpenChange,
  onSaved,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  onSaved: () => void
}) {
  const t = useT()
  const verge = useRoutingStore((s) => s.verge)
  const clashInfo = useRoutingStore((s) => s.clashInfo)
  const refreshVerge = useRoutingStore((s) => s.refreshVerge)

  const [mixedPort, setMixedPort] = useState('7897')
  const [socksEnabled, setSocksEnabled] = useState(false)
  const [socksPort, setSocksPort] = useState('7898')
  const [httpEnabled, setHttpEnabled] = useState(false)
  const [httpPort, setHttpPort] = useState('7899')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    const timer = window.setTimeout(() => {
      setError(null)
      setMixedPort(
        String(verge?.verge_mixed_port ?? clashInfo?.mixed_port ?? 7897),
      )
      setSocksEnabled(verge?.verge_socks_enabled === true)
      setSocksPort(
        String(verge?.verge_socks_port ?? clashInfo?.socks_port ?? 7898),
      )
      setHttpEnabled(verge?.verge_http_enabled === true)
      setHttpPort(String(verge?.verge_port ?? clashInfo?.port ?? 7899))
    }, 0)
    return () => window.clearTimeout(timer)
  }, [open, verge, clashInfo])

  const parsePort = (raw: string): number | null => {
    const n = Number(raw)
    return Number.isInteger(n) && n >= 1 && n <= 65535 ? n : null
  }

  const handleSave = async () => {
    const mixed = parsePort(mixedPort)
    const socks = parsePort(socksPort)
    const http = parsePort(httpPort)
    if (!mixed || !socks || !http) {
      setError(t.clashPortInvalid)
      return
    }
    const payload: ProxyPortSettings = {
      mixedPort: mixed,
      socks: { enabled: socksEnabled, port: socks },
      http: { enabled: httpEnabled, port: http },
      redir: {
        enabled: verge?.verge_redir_enabled === true,
        port: verge?.verge_redir_port ?? 7892,
      },
      tproxy: {
        enabled: verge?.verge_tproxy_enabled === true,
        port: verge?.verge_tproxy_port ?? 7893,
      },
    }
    setSaving(true)
    setError(null)
    try {
      const outcome = await saveProxyPorts(payload)
      if (outcome.status === 'conflict') {
        setError(
          `${t.clashPortConflictPrefix}${outcome.port} (${outcome.transport.toUpperCase()})`,
        )
        return
      }
      await refreshVerge()
      onSaved()
      onOpenChange(false)
    } catch (err) {
      setError(normalizeCommandError(err))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t.clashPortDialogTitle}</DialogTitle>
          <DialogDescription>{t.clashPortDialogDesc}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-3 text-xs">
          <label className="flex items-center justify-between gap-3">
            <span className="font-medium text-foreground">
              {t.clashMixedPortLabel}
            </span>
            <Input
              type="number"
              className="w-28 font-mono"
              value={mixedPort}
              onChange={(e) => setMixedPort(e.target.value)}
            />
          </label>
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <Switch
                checked={socksEnabled}
                onCheckedChange={setSocksEnabled}
              />
              <span className="font-medium text-foreground">
                {t.clashSocksPortLabel}
              </span>
            </div>
            <Input
              type="number"
              className="w-28 font-mono"
              disabled={!socksEnabled}
              value={socksPort}
              onChange={(e) => setSocksPort(e.target.value)}
            />
          </div>
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <Switch checked={httpEnabled} onCheckedChange={setHttpEnabled} />
              <span className="font-medium text-foreground">
                {t.clashHttpPortLabel}
              </span>
            </div>
            <Input
              type="number"
              className="w-28 font-mono"
              disabled={!httpEnabled}
              value={httpPort}
              onChange={(e) => setHttpPort(e.target.value)}
            />
          </div>
        </div>
        {error && (
          <p className="rounded border border-destructive/30 bg-destructive/10 px-2.5 py-1.5 text-xs text-destructive">
            {error}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={() => onOpenChange(false)}>
            {t.cancelBtn}
          </Button>
          <Button
            disabled={saving}
            onClick={() => {
              void handleSave()
            }}
          >
            {saving ? t.savingBtn : t.clashPortSaveBtn}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
