import {
  Activity,
  ArrowDown,
  ArrowUp,
  CloudDownload,
  CloudUpload,
  Cpu,
  Link2,
} from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'

import {
  type RuntimeTrafficSnapshot,
  fetchRuntimeTrafficSnapshot,
} from '@/api/dashboard'
import { Button } from '@/components/ui/button'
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

function formatRate(bps: number): string {
  return `${formatBytes(bps)}/s`
}

function buildPolyline(
  points: TrafficSamplePoint[],
  accessor: (p: TrafficSamplePoint) => number,
  maxVal: number,
  width: number,
  height: number,
): string {
  if (points.length === 0) return ''
  if (points.length === 1) {
    const y = height - (accessor(points[0]!) / maxVal) * height
    return `0,${y.toFixed(1)} ${width},${y.toFixed(1)}`
  }
  return points
    .map((pt, idx) => {
      const x = (idx / (points.length - 1)) * width
      const y = height - Math.min(1, accessor(pt) / maxVal) * height
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
}

function formatClock(ts: number): string {
  const d = new Date(ts)
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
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
        let upBps = 0
        let downBps = 0
        if (
          prev &&
          snap.uploadTotal >= prev.up &&
          snap.downloadTotal >= prev.down
        ) {
          const dt = Math.max(0.2, (now - prev.ts) / 1000)
          upBps = (snap.uploadTotal - prev.up) / dt
          downBps = (snap.downloadTotal - prev.down) / dt
        }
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
    const timer = window.setInterval(() => {
      void poll()
    }, 1000)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [])

  const visibleSamples = useMemo(() => {
    const sliceCount = Math.min(samples.length, windowSecs)
    return samples.slice(-sliceCount)
  }, [samples, windowSecs])

  const maxBps = useMemo(() => {
    let peak = 1024
    for (const s of visibleSamples) {
      if (s.upBps > peak) peak = s.upBps
      if (s.downBps > peak) peak = s.downBps
    }
    return peak * 1.15
  }, [visibleSamples])

  const chartW = 640
  const chartH = 92
  const upLine = buildPolyline(
    visibleSamples,
    (p) => p.upBps,
    maxBps,
    chartW,
    chartH,
  )
  const downLine = buildPolyline(
    visibleSamples,
    (p) => p.downBps,
    maxBps,
    chartW,
    chartH,
  )
  const currentSample = visibleSamples[visibleSamples.length - 1]
  const upSpeed = currentSample?.upBps ?? 0
  const downSpeed = currentSample?.downBps ?? 0

  const windowOptions: Array<{ value: WindowSeconds; label: string }> = [
    { value: 60, label: t.trafficWindow1m },
    { value: 300, label: t.trafficWindow5m },
    { value: 600, label: t.trafficWindow10m },
  ]

  const statTiles = [
    {
      label: t.trafficUpSpeed,
      value: formatRate(upSpeed),
      icon: ArrowUp,
      tone: 'border-warning/25 bg-warning/10 text-warning',
    },
    {
      label: t.trafficDownSpeed,
      value: formatRate(downSpeed),
      icon: ArrowDown,
      tone: 'border-primary/25 bg-primary/10 text-primary',
    },
    {
      label: t.trafficActiveConns,
      value: latest.coreRunning ? String(latest.activeConnections) : '—',
      icon: Link2,
      tone: 'border-success/25 bg-success/10 text-success',
    },
    {
      label: t.trafficUpTotal,
      value: formatBytes(latest.uploadTotal),
      icon: CloudUpload,
      tone: 'border-warning/25 bg-warning/10 text-warning',
    },
    {
      label: t.trafficDownTotal,
      value: formatBytes(latest.downloadTotal),
      icon: CloudDownload,
      tone: 'border-primary/25 bg-primary/10 text-primary',
    },
    {
      label: t.trafficCoreMem,
      value: latest.coreRunning
        ? formatBytes(latest.memoryBytes)
        : t.trafficCoreStopped,
      icon: Cpu,
      tone: 'border-destructive/25 bg-destructive/10 text-destructive',
    },
  ]

  const timeTicks = useMemo(() => {
    if (visibleSamples.length < 2) return []
    const step = Math.max(1, Math.floor((visibleSamples.length - 1) / 4))
    const ticks: Array<{ ts: number; label: string }> = []
    for (let i = 0; i < visibleSamples.length; i += step) {
      const sample = visibleSamples[i]!
      ticks.push({ ts: sample.ts, label: formatClock(sample.ts) })
    }
    return ticks.slice(0, 5)
  }, [visibleSamples])

  return (
    <Card>
      <CardContent className="flex flex-col gap-3 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="flex h-7 w-7 items-center justify-center rounded-md bg-warning/15 text-warning">
              <Activity className="h-4 w-4" />
            </span>
            <h2 className="text-sm font-semibold text-foreground">
              {t.trafficTitle}
            </h2>
          </div>

          <div className="flex items-center gap-1 rounded-md border border-border bg-muted p-0.5">
            {windowOptions.map((opt) => (
              <Button
                key={opt.value}
                size="sm"
                variant={windowSecs === opt.value ? 'default' : 'ghost'}
                className="h-6 px-2 text-[11px]"
                onClick={() => setWindowSecs(opt.value)}
              >
                {opt.label}
              </Button>
            ))}
          </div>
        </div>

        <div className="relative rounded-md border border-border bg-muted/40 px-2.5 pt-2 pb-1.5">
          <div className="mb-1 flex items-center justify-between text-[10px] text-muted-foreground">
            <span className="font-mono">{formatRate(maxBps)}</span>
            <div className="flex items-center gap-3 font-medium">
              <span className="text-warning">{t.trafficLegendUp}</span>
              <span className="text-primary">{t.trafficLegendDown}</span>
            </div>
          </div>

          <svg
            viewBox={`0 0 ${chartW} ${chartH}`}
            className="h-24 w-full overflow-visible"
            preserveAspectRatio="none"
          >
            <line
              x1={0}
              y1={chartH / 2}
              x2={chartW}
              y2={chartH / 2}
              stroke="currentColor"
              strokeOpacity={0.12}
              strokeDasharray="4 4"
            />
            {downLine && (
              <>
                <polygon
                  points={`0,${chartH} ${downLine} ${chartW},${chartH}`}
                  fill="var(--primary)"
                  fillOpacity={0.14}
                />
                <polyline
                  fill="none"
                  stroke="var(--primary)"
                  strokeWidth={2}
                  points={downLine}
                />
              </>
            )}
            {upLine && (
              <polyline
                fill="none"
                stroke="var(--warning)"
                strokeWidth={2}
                points={upLine}
              />
            )}
          </svg>

          <div className="mt-1 flex items-center justify-between font-mono text-[10px] text-muted-foreground">
            <span>0 B/s</span>
            <div className="flex gap-6">
              {timeTicks.map((tick) => (
                <span key={tick.ts}>{tick.label}</span>
              ))}
            </div>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
          {statTiles.map((tile) => {
            const Icon = tile.icon
            return (
              <div
                key={tile.label}
                className={cn(
                  'flex items-center gap-2.5 rounded-lg border px-3 py-2',
                  tile.tone,
                )}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <div className="min-w-0">
                  <div className="truncate text-[11px] text-muted-foreground">
                    {tile.label}
                  </div>
                  <div className="truncate font-mono text-xs font-semibold text-foreground">
                    {tile.value}
                  </div>
                </div>
              </div>
            )
          })}
        </div>
      </CardContent>
    </Card>
  )
}
