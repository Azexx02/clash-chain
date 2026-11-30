import { useState } from 'react'

import type { BudgetStatusView, ProbeSettings } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input, Textarea } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { formatBytes } from '@/lib/utils'

interface ProbeBudgetSettingsProps {
  probe: ProbeSettings
  probePort: number
  budget: BudgetStatusView | null
  onSave: (next: ProbeSettings) => Promise<boolean>
}

function parseIntOrDefault(raw: string, fallback: number, min: number): number {
  const val = Number.parseInt(raw, 10)
  return Number.isFinite(val) && val >= min ? val : fallback
}

export function ProbeBudgetSettings({
  probe,
  probePort,
  budget,
  onSave,
}: ProbeBudgetSettingsProps) {
  const [enabled, setEnabled] = useState(probe.enabled)
  const [intervalText, setIntervalText] = useState(
    String(probe.guardIntervalSecs),
  )
  const [ipEchoUrl, setIpEchoUrl] = useState(probe.ipEchoUrl)
  const [throughputUrl, setThroughputUrl] = useState(probe.throughputProbeUrl)
  const [perExitMbText, setPerExitMbText] = useState(
    String(probe.perExitDailyBudgetMb),
  )
  const [globalMbText, setGlobalMbText] = useState(
    String(probe.globalDailyBudgetMb),
  )
  const [maxRttText, setMaxRttText] = useState(String(probe.max2hopRttMs))
  const [maxDetourText, setMaxDetourText] = useState(String(probe.maxDetourMs))
  const [targetsText, setTargetsText] = useState(probe.targets.join('\n'))
  const [saving, setSaving] = useState(false)
  const [savedFlag, setSavedFlag] = useState(false)

  const handleSave = async () => {
    const targets = targetsText
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s !== '')
    setSaving(true)
    setSavedFlag(false)
    try {
      const ok = await onSave({
        ...probe,
        enabled,
        guardIntervalSecs: parseIntOrDefault(intervalText, 60, 10),
        targets,
        ipEchoUrl: ipEchoUrl.trim() || probe.ipEchoUrl,
        throughputProbeUrl: throughputUrl.trim() || probe.throughputProbeUrl,
        perExitDailyBudgetMb: parseIntOrDefault(perExitMbText, 50, 1),
        globalDailyBudgetMb: parseIntOrDefault(globalMbText, 80, 1),
        max2hopRttMs: parseIntOrDefault(maxRttText, 650, 100),
        maxDetourMs: parseIntOrDefault(maxDetourText, 150, 0),
      })
      if (ok) {
        setSavedFlag(true)
      }
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-4 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border px-3.5 py-2.5">
        <div>
          <p className="text-sm font-medium text-foreground">
            启用 Guard 守护与端到端自动择优
          </p>
          <p className="text-xs text-muted-foreground">
            专用探测监听器端口：{probePort} · 休眠与暂停出口维持 0 探测
          </p>
        </div>
        <div className="flex items-center gap-3">
          {budget && (
            <Badge variant="outline">
              今日全局预算: {formatBytes(budget.globalUsedBytes)} /{' '}
              {formatBytes(budget.globalLimitBytes)}
            </Badge>
          )}
          <Switch checked={enabled} onCheckedChange={setEnabled} />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            Guard 巡检间隔（秒，最小 10s）
          </span>
          <Input
            type="number"
            min={10}
            value={intervalText}
            onChange={(e) => setIntervalText(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            真实出口 IP Echo 服务地址
          </span>
          <Input
            value={ipEchoUrl}
            onChange={(e) => setIpEchoUrl(e.target.value)}
            placeholder="https://api.ipify.org"
          />
        </div>
        <div className="flex flex-col gap-1 md:col-span-2">
          <span className="font-medium text-foreground">
            吞吐量测速目标 URL（2.5s / 1MB 双上限窗口）
          </span>
          <Input
            value={throughputUrl}
            onChange={(e) => setThroughputUrl(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            单出口每日预算上限（MB，默认 50）
          </span>
          <Input
            type="number"
            min={1}
            value={perExitMbText}
            onChange={(e) => setPerExitMbText(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            全局每日预算硬顶（MB，默认 80）
          </span>
          <Input
            type="number"
            min={1}
            value={globalMbText}
            onChange={(e) => setGlobalMbText(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            2 跳剪枝绝对 RTT 上限（ms，默认 650）
          </span>
          <Input
            type="number"
            min={100}
            value={maxRttText}
            onChange={(e) => setMaxRttText(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            2 跳最大允许绕路增量 Δdetour（ms，默认 150）
          </span>
          <Input
            type="number"
            min={0}
            value={maxDetourText}
            onChange={(e) => setMaxDetourText(e.target.value)}
          />
        </div>
      </div>

      <div className="flex flex-col gap-1">
        <span className="font-medium text-foreground">
          多目标连通性验证端点 (每行一个 URL)
        </span>
        <Textarea
          value={targetsText}
          onChange={(e) => setTargetsText(e.target.value)}
          className="min-h-20 font-mono text-xs"
        />
      </div>

      <div className="flex items-center justify-end gap-3">
        {savedFlag && (
          <span className="text-xs text-success">探测与预算配置已应用</span>
        )}
        <Button
          size="sm"
          disabled={saving}
          onClick={() => {
            void handleSave()
          }}
        >
          {saving ? '保存中…' : '保存探测与预算策略'}
        </Button>
      </div>
    </div>
  )
}
