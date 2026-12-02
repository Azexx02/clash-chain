import { useState } from 'react'

import type { BudgetStatusView, ProbeSettings } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input, Textarea } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { formatBytes } from '@/lib/utils'
import { useT } from '@/locales/messages'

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
  const t = useT()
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
            {t.probeEnableTitle}
          </p>
          <p className="text-xs text-muted-foreground">
            {t.probeEnableDescPrefix}
            {probePort}
            {t.probeEnableDescSuffix}
          </p>
        </div>
        <div className="flex items-center gap-3">
          {budget && (
            <Badge variant="outline">
              {t.probeTodayGlobalBudget}
              {formatBytes(budget.globalUsedBytes)} /{' '}
              {formatBytes(budget.globalLimitBytes)}
            </Badge>
          )}
          <Switch checked={enabled} onCheckedChange={setEnabled} />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            {t.probeIntervalLabel}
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
            {t.probeIpEchoLabel}
          </span>
          <Input
            value={ipEchoUrl}
            onChange={(e) => setIpEchoUrl(e.target.value)}
            placeholder="https://api.ipify.org"
          />
        </div>
        <div className="flex flex-col gap-1 md:col-span-2">
          <span className="font-medium text-foreground">
            {t.probeThroughputUrlLabel}
          </span>
          <Input
            value={throughputUrl}
            onChange={(e) => setThroughputUrl(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            {t.probePerExitMbLabel}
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
            {t.probeGlobalMbLabel}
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
            {t.probeMaxRttLabel}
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
            {t.probeMaxDetourLabel}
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
          {t.probeTargetsLabel}
        </span>
        <Textarea
          value={targetsText}
          onChange={(e) => setTargetsText(e.target.value)}
          className="min-h-20 font-mono text-xs"
        />
      </div>

      <div className="flex items-center justify-end gap-3">
        {savedFlag && (
          <span className="text-xs text-success">{t.probeSavedMsg}</span>
        )}
        <Button
          size="sm"
          disabled={saving}
          onClick={() => {
            void handleSave()
          }}
        >
          {saving ? t.savingBtn : t.probeSaveBtn}
        </Button>
      </div>
    </div>
  )
}
