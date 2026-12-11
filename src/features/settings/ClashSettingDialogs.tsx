import { Check, Copy } from 'lucide-react'
import { useEffect, useState } from 'react'

import {
  type NetworkInterfaceView_Serialize,
  fetchDnsConfigContent,
  fetchNetworkInterfacesInfo,
  saveDnsConfigYaml,
} from '@/api/dashboard'
import { normalizeCommandError } from '@/api/tauri'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { useT } from '@/locales/messages'

const DEFAULT_DNS_YAML = `enable: true
ipv6: false
enhanced-mode: redir-host
respect-rules: true
default-nameserver:
  - 223.5.5.5
  - 119.29.29.29
nameserver:
  - https://1.1.1.1/dns-query
  - https://8.8.8.8/dns-query
nameserver-policy:
  'geosite:cn,private':
    - https://dns.alidns.com/dns-query
    - https://doh.pub/dns-query
direct-nameserver:
  - 223.5.5.5
  - 119.29.29.29
proxy-server-nameserver:
  - 223.5.5.5
  - 119.29.29.29
`

export function LanInfoDialog({
  open,
  onOpenChange,
  mixedPort,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  mixedPort: number
}) {
  const t = useT()
  const [ifaces, setIfaces] = useState<NetworkInterfaceView_Serialize[]>([])
  const [copiedAddr, setCopiedAddr] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    let active = true
    void fetchNetworkInterfacesInfo()
      .then((list) => {
        if (active) setIfaces(list)
      })
      .catch(() => {
        if (active) setIfaces([])
      })
    return () => {
      active = false
    }
  }, [open])

  const entries: Array<{ iface: string; address: string }> = []
  for (const item of ifaces) {
    for (const addr of item.addr) {
      const ip = addr.V4?.ip ?? addr.V6?.ip
      if (!ip || ip === '127.0.0.1' || ip === '::1') continue
      const formatted = addr.V6 ? `[${ip}]:${mixedPort}` : `${ip}:${mixedPort}`
      entries.push({ iface: item.name, address: formatted })
    }
  }

  const copyAddr = async (address: string) => {
    try {
      await navigator.clipboard.writeText(address)
      setCopiedAddr(address)
      window.setTimeout(() => setCopiedAddr(null), 1200)
    } catch {
      // Ignore clipboard failures.
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t.clashLanDialogTitle}</DialogTitle>
          <DialogDescription>{t.clashLanDialogDesc}</DialogDescription>
        </DialogHeader>
        <div className="flex max-h-72 flex-col gap-2 overflow-y-auto pr-1 text-xs">
          {entries.length === 0 ? (
            <p className="py-4 text-center text-muted-foreground">
              {t.clashLanEmpty}
            </p>
          ) : (
            entries.map((entry) => (
              <div
                key={`${entry.iface}-${entry.address}`}
                className="flex items-center justify-between gap-2 rounded-md border border-border bg-muted/40 px-3 py-2"
              >
                <div className="min-w-0">
                  <div className="truncate font-medium text-foreground">
                    {entry.iface}
                  </div>
                  <div className="truncate font-mono text-muted-foreground">
                    {entry.address}
                  </div>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    void copyAddr(entry.address)
                  }}
                >
                  {copiedAddr === entry.address ? (
                    <Check className="h-3.5 w-3.5 text-success" />
                  ) : (
                    <Copy className="h-3.5 w-3.5" />
                  )}
                </Button>
              </div>
            ))
          )}
        </div>
      </DialogContent>
    </Dialog>
  )
}

export function DnsOverrideDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const t = useT()
  const [yamlText, setYamlText] = useState(DEFAULT_DNS_YAML)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [savedNotice, setSavedNotice] = useState(false)

  useEffect(() => {
    if (!open) return
    let active = true
    void fetchDnsConfigContent()
      .then((content) => {
        if (!active) return
        setError(null)
        setSavedNotice(false)
        setYamlText(content?.trim() ? content : DEFAULT_DNS_YAML)
      })
      .catch((err) => {
        if (active) setError(normalizeCommandError(err))
      })
    return () => {
      active = false
    }
  }, [open])

  const handleSave = async () => {
    setSaving(true)
    setError(null)
    setSavedNotice(false)
    try {
      await saveDnsConfigYaml(yamlText)
      setSavedNotice(true)
    } catch (err) {
      setError(normalizeCommandError(err))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>{t.clashDnsDialogTitle}</DialogTitle>
          <DialogDescription>{t.clashDnsDialogDesc}</DialogDescription>
        </DialogHeader>
        <textarea
          value={yamlText}
          onChange={(e) => setYamlText(e.target.value)}
          rows={13}
          spellCheck={false}
          className="w-full rounded-md border border-input bg-background p-3 font-mono text-xs text-foreground focus:outline-none focus:ring-2 focus:ring-ring"
        />
        {error && (
          <p className="rounded border border-destructive/30 bg-destructive/10 px-2.5 py-1.5 text-xs text-destructive">
            {error}
          </p>
        )}
        {savedNotice && (
          <p className="text-xs text-success">{t.clashDnsSaved}</p>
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
            {saving ? t.savingBtn : t.clashDnsSaveBtn}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
