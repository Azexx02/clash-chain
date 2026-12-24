import { Eye, EyeOff, MapPin, RefreshCw } from 'lucide-react'
import { useEffect, useState } from 'react'

import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { IP_AUTO_REFRESH_SECS, useIpInfoStore } from '@/stores/ipInfoStore'

function countryFlagEmoji(code: string): string {
  const upper = code.trim().toUpperCase()
  if (!/^[A-Z]{2}$/.test(upper)) return '🌐'
  return String.fromCodePoint(
    0x1f1e6 + upper.charCodeAt(0) - 65,
    0x1f1e6 + upper.charCodeAt(1) - 65,
  )
}

function computeRemainingSecs(fetchedAt: number | null, nowMs: number): number {
  if (fetchedAt === null) return IP_AUTO_REFRESH_SECS
  const elapsed = Math.max(0, Math.floor((nowMs - fetchedAt) / 1000))
  return Math.max(0, IP_AUTO_REFRESH_SECS - elapsed)
}

interface IpInfoCardProps {
  outboundKey: string
  knownExitIp: string | null
}

export function IpInfoCard({ outboundKey, knownExitIp }: IpInfoCardProps) {
  const t = useT()
  const info = useIpInfoStore((s) => s.info)
  const isPartial = useIpInfoStore((s) => s.isPartial)
  const fetchedAt = useIpInfoStore((s) => s.fetchedAt)
  const loading = useIpInfoStore((s) => s.loading)
  const error = useIpInfoStore((s) => s.error)
  const refreshIp = useIpInfoStore((s) => s.refreshIp)

  const [showIp, setShowIp] = useState(false)
  const [copied, setCopied] = useState(false)
  const [nowMs, setNowMs] = useState(() => Date.now())
  const remaining = computeRemainingSecs(fetchedAt, nowMs)

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void refreshIp(outboundKey, knownExitIp, false)
    }, 350)
    return () => {
      window.clearTimeout(timer)
    }
  }, [knownExitIp, outboundKey, refreshIp])

  useEffect(() => {
    const interval = window.setInterval(() => {
      if (document.hidden) return
      const now = Date.now()
      setNowMs(now)
      const next = computeRemainingSecs(
        useIpInfoStore.getState().fetchedAt,
        now,
      )
      if (next <= 0 && !useIpInfoStore.getState().loading) {
        void refreshIp(outboundKey, knownExitIp, true)
      }
    }, 1000)
    return () => {
      window.clearInterval(interval)
    }
  }, [knownExitIp, outboundKey, refreshIp])

  const handleCopyIp = async () => {
    if (!info?.ip) return
    try {
      await navigator.clipboard.writeText(info.ip)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1500)
    } catch {
      // Clipboard unavailable in restricted context.
    }
  }

  const pendingFieldText =
    isPartial && loading ? t.ipUpdatingFields : t.ipUnknown

  const locationText =
    [info?.city, info?.region, info?.country]
      .filter((v, i, arr) => Boolean(v) && arr.indexOf(v) === i)
      .join(', ') || pendingFieldText

  const coordsText =
    info && !isPartial
      ? [
          info.countryCode || '--',
          info.longitude != null ? info.longitude.toFixed(2) : '0.00',
          info.latitude != null ? info.latitude.toFixed(2) : '0.00',
        ].join(', ')
      : ''

  return (
    <Card>
      <CardContent className="flex flex-col gap-3 p-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="flex h-7 w-7 items-center justify-center rounded-md bg-primary/10 text-primary">
              <MapPin className="h-4 w-4" />
            </span>
            <h2 className="text-sm font-semibold text-foreground">
              {t.ipCardTitle}
            </h2>
            {loading && (
              <Badge variant="secondary" className="gap-1.5 text-[11px]">
                <RefreshCw className="h-3 w-3 animate-spin" />
                <span>{t.ipRefreshing}</span>
              </Badge>
            )}
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="h-7 w-7"
            disabled={loading}
            title={t.ipRefreshTip}
            onClick={() => {
              void refreshIp(outboundKey, knownExitIp, true)
            }}
          >
            <RefreshCw
              className={cn('h-3.5 w-3.5', loading && 'animate-spin')}
            />
          </Button>
        </div>

        {error && !info ? (
          <div className="flex items-center justify-between gap-2 rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive">
            <span className="truncate">
              {t.ipLoadFailed}: {error}
            </span>
            <Button
              size="sm"
              variant="outline"
              onClick={() => {
                void refreshIp(outboundKey, knownExitIp, true)
              }}
            >
              {t.ipRetryBtn}
            </Button>
          </div>
        ) : !info ? (
          <div className="relative py-4">
            <div className="grid grid-cols-1 gap-2.5 opacity-45 blur-[2px] sm:grid-cols-2">
              <div className="h-4 w-32 rounded bg-muted" />
              <div className="h-4 w-44 rounded bg-muted" />
              <div className="h-4 w-40 rounded bg-muted" />
              <div className="h-4 w-36 rounded bg-muted" />
            </div>
            <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
              <span className="inline-flex items-center gap-1.5 rounded-full border border-border bg-card/90 px-3 py-1 text-xs font-medium text-foreground shadow-sm">
                <RefreshCw className="h-3.5 w-3.5 animate-spin text-primary" />
                <span>{t.ipLoading}</span>
              </span>
            </div>
          </div>
        ) : (
          <div className="relative">
            <div
              className={cn(
                'grid grid-cols-1 gap-3 text-xs transition-all duration-200 sm:grid-cols-2',
                loading &&
                  'pointer-events-none select-none opacity-55 blur-[3px]',
              )}
            >
              <div className="flex flex-col gap-1.5">
                <div className="flex items-center gap-1.5 text-sm font-medium text-foreground">
                  <span>{countryFlagEmoji(info.countryCode)}</span>
                  <span className="truncate">
                    {info.country || pendingFieldText}
                  </span>
                </div>
                <div className="flex items-center gap-1.5 text-muted-foreground">
                  <span>{t.ipLabel}:</span>
                  <button
                    type="button"
                    title={t.ipCopyTip}
                    onClick={() => {
                      void handleCopyIp()
                    }}
                    className="truncate font-mono text-foreground hover:text-primary"
                  >
                    {showIp ? info.ip : '••••••••••'}
                  </button>
                  <button
                    type="button"
                    title={showIp ? t.ipHideTip : t.ipShowTip}
                    onClick={() => setShowIp((prev) => !prev)}
                    className="text-muted-foreground hover:text-foreground"
                  >
                    {showIp ? (
                      <EyeOff className="h-3.5 w-3.5" />
                    ) : (
                      <Eye className="h-3.5 w-3.5" />
                    )}
                  </button>
                  {copied && (
                    <span className="text-[11px] text-success">
                      {t.ipCopied}
                    </span>
                  )}
                </div>
                <div className="text-muted-foreground">
                  {t.ipAsnLabel}:{' '}
                  <span className="font-mono text-foreground">
                    {info.asn > 0
                      ? `AS${info.asn}`
                      : isPartial && loading
                        ? '…'
                        : 'N/A'}
                  </span>
                </div>
              </div>

              <div className="flex flex-col gap-1 text-muted-foreground">
                <div className="truncate">
                  {t.ipIspLabel}:{' '}
                  <span className="text-foreground">
                    {info.isp || pendingFieldText}
                  </span>
                </div>
                <div className="truncate">
                  {t.ipOrgLabel}:{' '}
                  <span className="text-foreground">
                    {info.org || pendingFieldText}
                  </span>
                </div>
                <div className="truncate">
                  {t.ipLocationLabel}:{' '}
                  <span className="text-foreground">{locationText}</span>
                </div>
                <div className="truncate">
                  {t.ipTimezoneLabel}:{' '}
                  <span className="text-foreground">
                    {info.timezone || pendingFieldText}
                  </span>
                </div>
              </div>
            </div>
            {loading && (
              <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                <span className="inline-flex items-center gap-1.5 rounded-full border border-border bg-card/90 px-3 py-1 text-xs font-medium text-foreground shadow-sm">
                  <RefreshCw className="h-3.5 w-3.5 animate-spin text-primary" />
                  <span>{t.ipRefreshing}</span>
                </span>
              </div>
            )}
          </div>
        )}

        <div className="flex items-center justify-between border-t border-border pt-2 text-[11px] text-muted-foreground">
          <span>
            {t.ipAutoRefreshPrefix}
            {remaining}s
          </span>
          {coordsText && <span className="font-mono">{coordsText}</span>}
        </div>
      </CardContent>
    </Card>
  )
}
