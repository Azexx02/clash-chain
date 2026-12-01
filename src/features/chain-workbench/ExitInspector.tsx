import { Lock, Pause, Play } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  DirectToExitPolicy,
  ExitIpCheckResult,
  RelayTierMode,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { ScrollArea, Separator } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { ExitScanDialog } from '@/features/chain-workbench/ExitScanDialog'
import { ExitTelemetrySection } from '@/features/chain-workbench/ExitTelemetrySection'
import { useRoutingStore } from '@/stores/routingStore'
import { useExitTelemetry } from '@/stores/telemetryStore'

interface ExitInspectorProps {
  width: number
  exit: ChainExit | null
  saving: boolean
  onSaveExit: (next: ChainExit) => Promise<boolean>
  onTogglePause: (exitId: string, paused: boolean) => Promise<boolean>
  onVerifyIp: (exitId: string) => Promise<ExitIpCheckResult | null>
  onDeleteExit: (exitId: string) => Promise<boolean>
}

function ExitInspectorForm({
  exit,
  saving,
  onSaveExit,
  onTogglePause,
  onVerifyIp,
  onDeleteExit,
}: {
  exit: ChainExit
  saving: boolean
  onSaveExit: (next: ChainExit) => Promise<boolean>
  onTogglePause: (exitId: string, paused: boolean) => Promise<boolean>
  onVerifyIp: (exitId: string) => Promise<ExitIpCheckResult | null>
  onDeleteExit: (exitId: string) => Promise<boolean>
}) {
  const telemetry = useExitTelemetry(exit.id)
  const budget = useRoutingStore((s) => s.budget)
  const exitUsedBytes = budget?.perExitUsedBytes[exit.id] ?? 0
  const [displayName, setDisplayName] = useState(exit.displayName)
  const [ipCheck, setIpCheck] = useState<ExitIpCheckResult | null>(null)
  const [checkingIp, setCheckingIp] = useState(false)

  const handleRename = () => {
    const trimmed = displayName.trim()
    if (!trimmed || trimmed === exit.displayName) {
      return
    }
    void onSaveExit({ ...exit, displayName: trimmed })
  }

  const handleTierMode = (mode: RelayTierMode) => {
    if (mode === exit.relayPool.tierMode) {
      return
    }
    void onSaveExit({
      ...exit,
      relayPool: { ...exit.relayPool, tierMode: mode },
    })
  }

  const handleDirectPolicy = (policy: DirectToExitPolicy) => {
    void onSaveExit({ ...exit, directToExit: policy })
  }

  const handleCheckIp = async () => {
    setCheckingIp(true)
    try {
      const res = await onVerifyIp(exit.id)
      if (res) {
        setIpCheck(res)
      }
    } finally {
      setCheckingIp(false)
    }
  }

  const hasManual =
    exit.manualRoute.primary !== null || exit.manualRoute.backups.length > 0

  return (
    <div className="flex flex-col gap-4 p-3.5 text-xs">
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <Lock className="h-3.5 w-3.5 text-primary" />
            <span className="font-semibold text-foreground">出口检查器</span>
          </div>
          <Badge variant="outline">{exit.id}</Badge>
        </div>
        <div className="flex gap-1.5">
          <Input
            value={displayName}
            onChange={(e) => setDisplayName(e.target.value)}
            className="h-8 text-xs"
          />
          <Button
            size="sm"
            variant="outline"
            disabled={saving || displayName.trim() === exit.displayName}
            onClick={handleRename}
          >
            改名
          </Button>
        </div>
        <p className="text-[11px] text-muted-foreground">
          落地节点：{exit.exitNode.displayName} (
          {exit.exitNode.entryDomain || '直连'})
        </p>
      </div>

      <Separator />

      <div className="flex flex-col gap-2.5">
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">中继泳道拓扑</span>
          <Select
            value={exit.relayPool.tierMode}
            onValueChange={(v) => handleTierMode(v as RelayTierMode)}
          >
            <SelectTrigger className="h-8 text-xs">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="unified">单中继池（1跳 + 同池2跳）</SelectItem>
              <SelectItem value="split2_tier">
                分级中继（1级入口 → 2级中继）
              </SelectItem>
            </SelectContent>
          </Select>
        </div>

        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">直连落地策略</span>
          <Select
            value={exit.directToExit}
            onValueChange={(v) => handleDirectPolicy(v as DirectToExitPolicy)}
          >
            <SelectTrigger className="h-8 text-xs">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="candidate">
                参与最优 RTT 竞争（默认）
              </SelectItem>
              <SelectItem value="fallback_only">仅作末位兜底直连</SelectItem>
              <SelectItem value="off">禁用自动直连</SelectItem>
            </SelectContent>
          </Select>
        </div>

        <div className="flex items-center justify-between gap-2 rounded-md border border-border px-2.5 py-2">
          <div>
            <p className="font-medium text-foreground">严格手动路径模式</p>
            <p className="text-[11px] text-muted-foreground">
              手动路径全灭后直接阻断，禁止退回自动池
            </p>
          </div>
          <Switch
            checked={exit.manualRoute.strictManualOnly}
            onCheckedChange={(checked) => {
              void onSaveExit({
                ...exit,
                manualRoute: {
                  ...exit.manualRoute,
                  strictManualOnly: checked,
                },
              })
            }}
          />
        </div>

        <div className="flex items-center justify-between gap-2 rounded-md border border-border px-2.5 py-2">
          <div className="flex items-center gap-1.5">
            {exit.paused ? (
              <Play className="h-3.5 w-3.5 text-muted-foreground" />
            ) : (
              <Pause className="h-3.5 w-3.5 text-primary" />
            )}
            <div>
              <p className="font-medium text-foreground">暂停此出口 (零探测)</p>
              <p className="text-[11px] text-muted-foreground">
                停用探测且该链路暂不出网
              </p>
            </div>
          </div>
          <Switch
            checked={exit.paused}
            onCheckedChange={(checked) => {
              void onTogglePause(exit.id, checked)
            }}
          />
        </div>
      </div>

      <Separator />

      <ExitTelemetrySection
        saving={saving}
        hasManual={hasManual}
        telemetry={telemetry}
        perExitUsedBytes={exitUsedBytes}
        perExitLimitBytes={budget?.perExitLimitBytes ?? 50 * 1024 * 1024}
        ipCheck={ipCheck}
        checkingIp={checkingIp}
        onResetManual={() => {
          void onSaveExit({
            ...exit,
            manualRoute: {
              ...exit.manualRoute,
              primary: null,
              backups: [],
            },
          })
        }}
        onCheckIp={() => {
          void handleCheckIp()
        }}
        onDeleteExit={() => {
          void onDeleteExit(exit.id)
        }}
      />

      <ExitScanDialog exit={exit} />
    </div>
  )
}

export function ExitInspector({
  width,
  exit,
  saving,
  onSaveExit,
  onTogglePause,
  onVerifyIp,
  onDeleteExit,
}: ExitInspectorProps) {
  return (
    <aside
      style={{ width }}
      className="flex h-full shrink-0 flex-col border-l border-border bg-card"
    >
      <ScrollArea className="min-h-0 flex-1">
        {exit ? (
          <ExitInspectorForm
            key={exit.id}
            exit={exit}
            saving={saving}
            onSaveExit={onSaveExit}
            onTogglePause={onTogglePause}
            onVerifyIp={onVerifyIp}
            onDeleteExit={onDeleteExit}
          />
        ) : (
          <div className="p-4 text-xs text-muted-foreground">
            请在右侧泳道选择一个固定出口，或从左侧拖入节点创建新出口。
          </div>
        )}
      </ScrollArea>
    </aside>
  )
}
