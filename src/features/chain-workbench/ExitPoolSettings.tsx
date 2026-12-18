import { ChevronDown, ChevronRight, Pause, Play } from 'lucide-react'
import { useState } from 'react'

import type { DirectToExitPolicy, RelayTierMode } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { useT } from '@/locales/messages'

interface ExitPoolSettingsProps {
  tierMode: RelayTierMode
  maxHops: number
  autoMaxHops: number
  directToExit: DirectToExitPolicy
  strictManualOnly: boolean
  paused: boolean
  onTierModeChange: (mode: RelayTierMode) => void
  onMaxHopsChange: (hops: number) => void
  onAutoMaxHopsChange: (hops: number) => void
  onDirectPolicyChange: (policy: DirectToExitPolicy) => void
  onStrictManualChange: (checked: boolean) => void
  onTogglePause: (paused: boolean) => void
}

export function ExitPoolSettings({
  tierMode,
  maxHops,
  autoMaxHops,
  directToExit,
  strictManualOnly,
  paused,
  onTierModeChange,
  onMaxHopsChange,
  onAutoMaxHopsChange,
  onDirectPolicyChange,
  onStrictManualChange,
  onTogglePause,
}: ExitPoolSettingsProps) {
  const t = useT()
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const normalizedMaxHops = Math.min(4, Math.max(2, maxHops || 2))
  const normalizedAutoHops = Math.min(
    normalizedMaxHops,
    Math.max(1, autoMaxHops || 2),
  )
  const hasCustomHopSetting =
    normalizedMaxHops !== 2 || normalizedAutoHops !== 2

  const autoHint =
    normalizedAutoHops === 1
      ? t.inspectorAutoMaxHopsHint1
      : normalizedAutoHops === 2
        ? t.inspectorAutoMaxHopsHint2
        : t.inspectorAutoMaxHopsWarn

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex flex-col gap-1">
        <span className="font-medium text-foreground">
          {t.inspectorTopologyLabel}
        </span>
        <Select
          value={tierMode}
          onValueChange={(v) => onTierModeChange(v as RelayTierMode)}
        >
          <SelectTrigger className="h-8 text-xs">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="unified">{t.inspectorTierUnified}</SelectItem>
            <SelectItem value="split2_tier">{t.inspectorTierSplit}</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex flex-col gap-1">
        <span className="font-medium text-foreground">
          {t.inspectorDirectPolicyLabel}
        </span>
        <Select
          value={directToExit}
          onValueChange={(v) => onDirectPolicyChange(v as DirectToExitPolicy)}
        >
          <SelectTrigger className="h-8 text-xs">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="candidate">
              {t.inspectorDirectCandidate}
            </SelectItem>
            <SelectItem value="fallback_only">
              {t.inspectorDirectFallback}
            </SelectItem>
            <SelectItem value="off">{t.inspectorDirectOff}</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex items-center justify-between gap-2 rounded-md border border-border px-2.5 py-2">
        <div className="min-w-0">
          <p className="font-medium text-foreground">
            {t.inspectorStrictTitle}
          </p>
          <p className="text-[11px] text-muted-foreground">
            {t.inspectorStrictDesc}
          </p>
        </div>
        <Switch
          checked={strictManualOnly}
          onCheckedChange={onStrictManualChange}
        />
      </div>

      <div className="flex items-center justify-between gap-2 rounded-md border border-border px-2.5 py-2">
        <div className="flex min-w-0 items-center gap-1.5">
          {paused ? (
            <Play className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
          ) : (
            <Pause className="h-3.5 w-3.5 shrink-0 text-primary" />
          )}
          <div className="min-w-0">
            <p className="font-medium text-foreground">
              {t.inspectorPauseTitle}
            </p>
            <p className="text-[11px] text-muted-foreground">
              {t.inspectorPauseDesc}
            </p>
          </div>
        </div>
        <Switch checked={paused} onCheckedChange={onTogglePause} />
      </div>

      <div className="rounded-md border border-border">
        <button
          type="button"
          onClick={() => setAdvancedOpen((prev) => !prev)}
          className="flex w-full items-center justify-between gap-2 px-2.5 py-2 text-left hover:bg-muted/40"
        >
          <span className="flex items-center gap-1 font-medium text-foreground">
            {advancedOpen ? (
              <ChevronDown className="h-3.5 w-3.5 text-muted-foreground" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 text-muted-foreground" />
            )}
            {t.inspectorAdvancedTitle}
          </span>
          {hasCustomHopSetting && (
            <Badge variant="outline">
              {`${normalizedMaxHops}${t.inspectorAdvancedHopUnit} · ${t.inspectorAdvancedAutoPrefix}${normalizedAutoHops}${t.inspectorAdvancedHopUnit}`}
            </Badge>
          )}
        </button>

        {advancedOpen && (
          <div className="flex flex-col gap-2.5 border-t border-border px-2.5 py-2.5">
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.inspectorMaxHopsLabel}
              </span>
              <Select
                value={String(normalizedMaxHops)}
                onValueChange={(v) => {
                  const parsed = Number.parseInt(v, 10)
                  if (Number.isFinite(parsed)) onMaxHopsChange(parsed)
                }}
              >
                <SelectTrigger className="h-8 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="2">{t.inspectorMaxHops2}</SelectItem>
                  <SelectItem value="3">{t.inspectorMaxHops3}</SelectItem>
                  <SelectItem value="4">{t.inspectorMaxHops4}</SelectItem>
                </SelectContent>
              </Select>
              <p className="text-[11px] text-muted-foreground">
                {t.inspectorMaxHopsHint}
              </p>
            </div>

            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.inspectorAutoMaxHopsLabel}
              </span>
              <Select
                value={String(normalizedAutoHops)}
                onValueChange={(v) => {
                  const parsed = Number.parseInt(v, 10)
                  if (Number.isFinite(parsed)) onAutoMaxHopsChange(parsed)
                }}
              >
                <SelectTrigger className="h-8 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="1">{t.inspectorAutoMaxHops1}</SelectItem>
                  <SelectItem value="2">{t.inspectorAutoMaxHops2}</SelectItem>
                  <SelectItem value="3">{t.inspectorAutoMaxHops3}</SelectItem>
                  <SelectItem value="4">{t.inspectorAutoMaxHops4}</SelectItem>
                </SelectContent>
              </Select>
              <p
                className={
                  normalizedAutoHops >= 3
                    ? 'text-[11px] text-warning-foreground dark:text-warning'
                    : 'text-[11px] text-muted-foreground'
                }
              >
                {autoHint}
              </p>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
