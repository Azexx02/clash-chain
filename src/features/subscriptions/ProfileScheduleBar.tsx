import { Clock } from 'lucide-react'
import { useEffect, useState } from 'react'

import type { PrfOption_Serialize } from '@/api/bindings'
import { fetchNextUpdateTime } from '@/api/routing'
import { Switch } from '@/components/ui/switch'
import { useT } from '@/locales/messages'

const DEFAULT_INTERVAL_MINUTES = 1440

const PRESET_INTERVALS = [60, 180, 360, 720, 1440, 4320] as const

interface ProfileScheduleBarProps {
  uid: string
  updated: number | null
  option?: PrfOption_Serialize
  disabled: boolean
  onSaveSchedule: (
    uid: string,
    allowAutoUpdate: boolean,
    updateInterval: number | null,
  ) => void
}

function formatNextUpdate(ts: number | null): string | null {
  if (!ts || ts <= 0) return null
  const ms = ts > 1_000_000_000_000 ? ts : ts * 1000
  return new Date(ms).toLocaleString()
}

export function ProfileScheduleBar({
  uid,
  updated,
  option,
  disabled,
  onSaveSchedule,
}: ProfileScheduleBarProps) {
  const t = useT()
  const interval = option?.update_interval ?? null
  const autoEnabled =
    option?.allow_auto_update !== false && interval !== null && interval > 0
  const selectedInterval =
    interval !== null && interval > 0 ? interval : DEFAULT_INTERVAL_MINUTES
  const [nextUpdateTs, setNextUpdateTs] = useState<number | null>(null)

  useEffect(() => {
    if (!autoEnabled) {
      return
    }
    let cancelled = false
    const queryNext = () => {
      void fetchNextUpdateTime(uid)
        .then((ts) => {
          if (!cancelled) setNextUpdateTs(ts)
        })
        .catch(() => {
          if (!cancelled) setNextUpdateTs(null)
        })
    }
    queryNext()
    // Timer refreshes asynchronously right after patchProfile; re-query briefly when enabled.
    const delayed = window.setTimeout(queryNext, 400)
    return () => {
      cancelled = true
      window.clearTimeout(delayed)
    }
  }, [
    autoEnabled,
    option?.allow_auto_update,
    option?.update_interval,
    uid,
    updated,
  ])

  const presetLabel = (mins: number): string => {
    switch (mins) {
      case 60:
        return t.autoUpdateInterval1h
      case 180:
        return t.autoUpdateInterval3h
      case 360:
        return t.autoUpdateInterval6h
      case 720:
        return t.autoUpdateInterval12h
      case 1440:
        return t.autoUpdateInterval24h
      case 4320:
        return t.autoUpdateInterval72h
      default:
        return `${t.autoUpdateCustomPrefix}${mins}${t.autoUpdateCustomSuffix}`
    }
  }

  const isCustomInterval = !PRESET_INTERVALS.some(
    (preset) => preset === selectedInterval,
  )
  const nextText = formatNextUpdate(nextUpdateTs)

  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2 text-[11px] text-muted-foreground">
      <div className="flex items-center gap-2">
        <Switch
          checked={autoEnabled}
          disabled={disabled}
          onCheckedChange={(checked) => {
            onSaveSchedule(uid, checked, checked ? selectedInterval : interval)
          }}
        />
        <span className="text-foreground/80">{t.autoUpdateLabel}</span>
        {autoEnabled && (
          <select
            value={selectedInterval}
            disabled={disabled}
            onChange={(event) => {
              const nextMins = Number(event.target.value)
              if (Number.isFinite(nextMins) && nextMins > 0) {
                onSaveSchedule(uid, true, nextMins)
              }
            }}
            className="h-6 rounded border border-border bg-background px-1.5 text-[11px] text-foreground outline-none focus:border-primary"
          >
            {isCustomInterval && (
              <option value={selectedInterval}>
                {presetLabel(selectedInterval)}
              </option>
            )}
            {PRESET_INTERVALS.map((mins) => (
              <option key={mins} value={mins}>
                {presetLabel(mins)}
              </option>
            ))}
          </select>
        )}
      </div>

      <div className="flex items-center gap-1">
        <Clock className="h-3 w-3 shrink-0" />
        <span>
          {autoEnabled && nextText
            ? `${t.nextUpdatePrefix}${nextText}`
            : autoEnabled
              ? t.unrecordedUpdateTime
              : t.autoUpdateOff}
        </span>
      </div>
    </div>
  )
}
