import { Eye, EyeOff, MapPin, RefreshCw } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'

import { type IpInfoView, fetchIpInfo } from '@/api/dashboard'
import { normalizeCommandError } from '@/api/tauri'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'

const AUTO_REFRESH_SECS = 300

function countryFlagEmoji(code: string): string {
  const upper = code.trim().toUpperCase()
  if (!/^[A-Z]{2}$/.test(upper)) return '🌐'
  return String.fromCodePoint(
    0x1f1e6 + upper.charCodeAt(0) - 65,
    0x1f1e6 + upper.charCodeAt(1) - 65,
  )
}

interface IpInfoCardProps {
  outboundKey: string
}

export function IpInfoCard({ outboundKey }: IpInfoCardProps) {
  const t = useT()
  const [info, setInfo] = useState<IpInfoView | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [showIp, setShowIp] = useState(false)
  const [copied, setCopied] = useState(false)
  const [remaining, setRemaining] = useState(AUTO_REFRESH_SECS)
  const requestSeqRef = useRef(0)

  const refresh = useCallback(async () => {
    const seq = ++requestSeqRef.current
    setLoading(true)
    setError(null)
    try {
      const next = await fetchIpInfo()
      if (seq === requestSeqRef.current) {
        setInfo(next)
        setRemaining(AUTO_REFRESH_SECS)
      }
    } catch (err) {
      if (seq === requestSeqRef.current) {
        setError(normalizeCommandError(err))
      }
    } finally {
      if (seq === requestSeqRef.current) {
        setLoading(false)
      }
    }
  }, [])

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void refresh()
    }, 150)
    return () => {
      window.clearTimeout(timer)
    }
  }, [refresh, outboundKey])

  useEffect(() => {
    const interval = window.setInterval(() => {
      if (document.hidden) return
      setRemaining((prev) => {
        if (prev <= 1) {
          void refresh()
          return AUTO_REFRESH_SECS
        }
        return prev - 1
      })
    }, 1000)
    return () => {
      window.clearInterval(interval)
    }
  }, [refresh])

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

  const locationText =
    [info?.city, info?.region, info?.country]
      .filter((v, i, arr) => Boolean(v) && arr.indexOf(v) === i)
      .join(', ') || t.ipUnknown

  const coordsText = info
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
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="h-7 w-7"
            disabled={loading}
            title={t.ipRefreshTip}
            onClick={() => {
              void refresh()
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
                void refresh()
              }}
            >
              {t.ipRetryBtn}
            </Button>
          </div>
        ) : !info ? (
          <p className="py-3 text-xs text-muted-foreground">{t.ipLoading}</p>
        ) : (
          <div className="grid grid-cols-1 gap-3 text-xs sm:grid-cols-2">
            <div className="flex flex-col gap-1.5">
              <div className="flex items-center gap-1.5 text-sm font-medium text-foreground">
                <span>{countryFlagEmoji(info.countryCode)}</span>
                <span className="truncate">{info.country || t.ipUnknown}</span>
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
                  <span className="text-[11px] text-success">{t.ipCopied}</span>
                )}
              </div>
              <div className="text-muted-foreground">
                {t.ipAsnLabel}:{' '}
                <span className="font-mono text-foreground">
                  {info.asn > 0 ? `AS${info.asn}` : 'N/A'}
                </span>
              </div>
            </div>

            <div className="flex flex-col gap-1 text-muted-foreground">
              <div className="truncate">
                {t.ipIspLabel}:{' '}
                <span className="text-foreground">
                  {info.isp || t.ipUnknown}
                </span>
              </div>
              <div className="truncate">
                {t.ipOrgLabel}:{' '}
                <span className="text-foreground">
                  {info.org || t.ipUnknown}
                </span>
              </div>
              <div className="truncate">
                {t.ipLocationLabel}:{' '}
                <span className="text-foreground">{locationText}</span>
              </div>
              <div className="truncate">
                {t.ipTimezoneLabel}:{' '}
                <span className="text-foreground">
                  {info.timezone || t.ipUnknown}
                </span>
              </div>
            </div>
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
