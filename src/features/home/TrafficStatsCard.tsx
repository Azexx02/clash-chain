import {
  Activity,
  ArrowDown,
  ArrowUp,
  CloudDownload,
  CloudUpload,
  Cpu,
  Link2,
  type LucideIcon,
} from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'

import {
  type RuntimeTrafficSnapshot,
  fetchRuntimeTrafficSnapshot,
} from '@/api/dashboard'
import { Card, CardContent } from '@/components/ui/card'
import { cn, formatBytes } from '@/lib/utils'
import { useT } from '@/locales/messages'

interface TrafficSamplePoint {
  ts: number
  upBps: number
  downBps: number
}

type WindowSeconds = 60 | 300 | 600
const MAX_BUFFER_POINTS = 600
const CHART_W = 640
const CHART_H = 92
const AMBER_BADGE = 'bg-amber-500/12 text-amber-600 dark:text-amber-400'
const EMERALD_BADGE = 'bg-emerald-500/12 text-emerald-600 dark:text-emerald-400'

function buildPolyline(
  points: TrafficSamplePoint[],
  accessor: (p: TrafficSamplePoint) => number,
  maxVal: number,
): string {
  if (points.length === 0) return ''
  if (points.length === 1) {
    const y = CHART_H - (accessor(points[0]!) / maxVal) * CHART_H
    return `0,${y.toFixed(1)} ${CHART_W},${y.toFixed(1)}`
  }
  return points
    .map((pt, idx) => {
      const x = (idx / (points.length - 1)) * CHART_W
      const y = CHART_H - Math.min(1, accessor(pt) / maxVal) * CHART_H
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
}

function formatClock(ts: number, showSeconds: boolean): string {
  const d = new Date(ts)
  const hh = String(d.getHours()).padStart(2, '0')
  const mm = String(d.getMinutes()).padStart(2, '0')
  if (!showSeconds) return `${hh}:${mm}`
  const ss = String(d.getSeconds()).padStart(2, '0')
  return `${hh}:${mm}:${ss}`
}

export function TrafficStatsCard() {
  const t = useT()
  const [windowSecs, setWindowSecs] = useState<WindowSeconds>(600)
  const [samples, setSamples] = useState<TrafficSamplePoint[]>([])
  const [latest, setLatest] = useState<RuntimeTrafficSnapshot>({
    uploadTotal: 0,
    downloadTotal: 0,
    activeConnections: 0,
    memoryBytes: 0,
    coreRunning: false,
  })
  const prevRef = useRef<{
    ts: number
    up: number
    down: number
  } | null>(null)

  useEffect(() => {
    let active = true
    const poll = async () => {
      if (document.hidden) return
      try {
        const snap = await fetchRuntimeTrafficSnapshot()
        if (!active) return
        const now = Date.now()
        setLatest(snap)
        if (!snap.coreRunning) {
          prevRef.current = null
          return
        }
        const prev = prevRef.current
        const validDelta =
          prev && snap.uploadTotal >= prev.up && snap.downloadTotal >= prev.down
        const dt = validDelta ? Math.max(0.2, (now - prev.ts) / 1000) : 0
        const upBps = dt > 0 && prev ? (snap.uploadTotal - prev.up) / dt : 0
        const downBps =
          dt > 0 && prev ? (snap.downloadTotal - prev.down) / dt : 0
        prevRef.current = {
          ts: now,
          up: snap.uploadTotal,
          down: snap.downloadTotal,
        }
        setSamples((old) => [
          ...old.slice(-(MAX_BUFFER_POINTS - 1)),
          { ts: now, upBps, downBps },
        ])
      } catch {
        // Keep last sample on transient RPC read failure.
      }
    }

    void poll()
    const timer = window.setInterval(() => void poll(), 1000)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [])

  const visibleSamples = samples.slice(-Math.min(samples.length, windowSecs))

  const maxBps =
    visibleSamples.reduce(
      (peak, s) => Math.max(peak, s.upBps, s.downBps),
      1024,
    ) * 1.15
  const currentSample = visibleSamples.at(-1)

  const statTiles: Array<[string, string, LucideIcon, string]> = [
    [
      t.trafficUpSpeed,
      `${formatBytes(currentSample?.upBps ?? 0)}/s`,
      ArrowUp,
      AMBER_BADGE,
    ],
    [
      t.trafficDownSpeed,
      `${formatBytes(currentSample?.downBps ?? 0)}/s`,
      ArrowDown,
      EMERALD_BADGE,
    ],
    [
      t.trafficActiveConns,
      latest.coreRunning ? String(latest.activeConnections) : '—',
      Link2,
      'bg-teal-500/12 text-teal-600 dark:text-teal-400',
    ],
    [
      t.trafficUpTotal,
      formatBytes(latest.uploadTotal),
      CloudUpload,
      AMBER_BADGE,
    ],
    [
      t.trafficDownTotal,
      formatBytes(latest.downloadTotal),
      CloudDownload,
      EMERALD_BADGE,
    ],
    [
      t.trafficCoreMem,
      latest.coreRunning
        ? formatBytes(latest.memoryBytes)
        : t.trafficCoreStopped,
      Cpu,
      'bg-slate-500/12 text-slate-600 dark:text-slate-300',
    ],
  ]

  const chartSeries = [
    {
      id: 'traffic-down-fill',
      pts: buildPolyline(visibleSamples, (p) => p.downBps, maxBps),
      color: '#10b981',
      top: 0.16,
      bot: 0.01,
    },
    {
      id: 'traffic-up-fill',
      pts: buildPolyline(visibleSamples, (p) => p.upBps, maxBps),
      color: '#f59e0b',
      top: 0.08,
      bot: 0,
    },
  ]

  const timeTicks = useMemo(() => {
    const len = visibleSamples.length
    if (len === 0) return []
    if (len === 1) {
      const s = visibleSamples[0]!
      return [{ ts: s.ts, label: formatClock(s.ts, true) }]
    }
    const showSec =
      visibleSamples[len - 1]!.ts - visibleSamples[0]!.ts < 180_000
    const count = Math.min(5, len)
    return Array.from({ length: count }, (_, i) => {
      const s = visibleSamples[Math.round((i * (len - 1)) / (count - 1))]!
      return { ts: s.ts, label: formatClock(s.ts, showSec) }
    })
  }, [visibleSamples])

  return (
    <Card>
      <CardContent className="flex flex-col gap-3 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="flex h-7 w-7 items-center justify-center rounded-md bg-emerald-500/12 text-emerald-600 dark:text-emerald-400">
              <Activity className="h-4 w-4" />
            </span>
            <h2 className="text-sm font-semibold text-foreground">
              {t.trafficTitle}
            </h2>
          </div>

          <div className="flex items-center gap-1 rounded-md border border-border bg-muted/70 p-0.5">
            {(
              [
                [60, t.trafficWindow1m],
                [300, t.trafficWindow5m],
                [600, t.trafficWindow10m],
              ] as const
            ).map(([val, label]) => (
              <button
                key={val}
                type="button"
                className={cn(
                  'rounded px-2.5 py-0.5 text-[11px] font-medium transition-colors',
                  windowSecs === val
                    ? 'bg-background text-foreground shadow-xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onClick={() => setWindowSecs(val)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="relative rounded-md border border-border/80 bg-muted/30 px-3 pt-2 pb-2">
          <div className="mb-1 flex items-center justify-between text-[10px] text-muted-foreground">
            <span className="font-mono">{`${formatBytes(maxBps)}/s`}</span>
            <div className="flex items-center gap-3 font-medium">
              <span className="inline-flex items-center gap-1.5">
                <span className="h-2 w-2 rounded-full bg-amber-500" />
                {t.trafficLegendUp}
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="h-2 w-2 rounded-full bg-emerald-500" />
                {t.trafficLegendDown}
              </span>
            </div>
          </div>

          <div className="relative border-b border-border/60">
            <svg
              viewBox={`0 0 ${CHART_W} ${CHART_H}`}
              className="block h-24 w-full overflow-visible"
              preserveAspectRatio="none"
            >
              <defs>
                {chartSeries.map((s) => (
                  <linearGradient
                    key={s.id}
                    id={s.id}
                    x1="0"
                    y1="0"
                    x2="0"
                    y2="1"
                  >
                    <stop offset="0%" stopColor={s.color} stopOpacity={s.top} />
                    <stop
                      offset="100%"
                      stopColor={s.color}
                      stopOpacity={s.bot}
                    />
                  </linearGradient>
                ))}
              </defs>
              <line
                x1={0}
                y1={CHART_H / 2}
                x2={CHART_W}
                y2={CHART_H / 2}
                stroke="currentColor"
                strokeOpacity={0.1}
                strokeDasharray="4 4"
              />
              {chartSeries.map(
                (s) =>
                  s.pts && (
                    <g key={s.id}>
                      <polygon
                        points={`0,${CHART_H} ${s.pts} ${CHART_W},${CHART_H}`}
                        fill={`url(#${s.id})`}
                      />
                      <polyline
                        fill="none"
                        stroke={s.color}
                        strokeWidth={1.75}
                        points={s.pts}
                      />
                    </g>
                  ),
              )}
            </svg>
            <span className="pointer-events-none absolute bottom-0.5 left-0 font-mono text-[10px] text-muted-foreground/75">
              0 B/s
            </span>
          </div>

          <div className="mt-1.5 flex min-h-3.5 items-center justify-between font-mono text-[10px] text-muted-foreground">
            {timeTicks.map((tick) => (
              <span key={tick.ts}>{tick.label}</span>
            ))}
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
          {statTiles.map(([label, value, Icon, badgeClass]) => (
            <div
              key={label}
              className="flex items-center gap-2.5 rounded-lg border border-border/70 bg-muted/25 px-3 py-2"
            >
              <span
                className={cn(
                  'flex h-7 w-7 shrink-0 items-center justify-center rounded-md',
                  badgeClass,
                )}
              >
                <Icon className="h-3.5 w-3.5" />
              </span>
              <div className="min-w-0">
                <div className="truncate text-[11px] text-muted-foreground">
                  {label}
                </div>
                <div className="truncate font-mono text-xs font-semibold text-foreground">
                  {value}
                </div>
              </div>
            </div>
          ))}
        </div>
      </CardContent>
    </Card>
  )
}
