import { Lock, PanelRightClose, PanelRightOpen } from 'lucide-react'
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
import { ExitPoolSettings } from '@/features/chain-workbench/ExitPoolSettings'
import { ExitScanDialog } from '@/features/chain-workbench/ExitScanDialog'
import { ExitTelemetrySection } from '@/features/chain-workbench/ExitTelemetrySection'
import {
  setExitAutoMaxHops,
  setExitMaxHops,
  switchExitTierMode,
} from '@/features/chain-workbench/tierSwitch'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useExitTelemetry } from '@/stores/telemetryStore'
import { type IpVerifyOutcome, useTopologyStore } from '@/stores/topologyStore'

interface ExitInspectorProps {
  collapsed: boolean
  onToggleCollapse: () => void
  exit: ChainExit | null
  saving: boolean
  onSaveExit: (next: ChainExit) => Promise<boolean>
  onTogglePause: (exitId: string, paused: boolean) => Promise<boolean>
  onVerifyIp: (exitId: string) => Promise<IpVerifyOutcome>
  onDeleteExit: (exitId: string) => Promise<boolean>
}

function ExitInspectorForm({
  exit,
  saving,
  onToggleCollapse,
  onSaveExit,
  onTogglePause,
  onVerifyIp,
  onDeleteExit,
}: Omit<ExitInspectorProps, 'collapsed' | 'exit'> & { exit: ChainExit }) {
  const t = useT()
  const telemetry = useExitTelemetry(exit.id)
  const budget = useRoutingStore((s) => s.budget)
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const customGroups = useTopologyStore((s) => s.customGroups)
  const exitUsedBytes = budget?.perExitUsedBytes[exit.id] ?? 0
  const [displayName, setDisplayName] = useState(exit.displayName)
  const [ipCheck, setIpCheck] = useState<ExitIpCheckResult | null>(null)
  const [ipCheckError, setIpCheckError] = useState<string | null>(null)
  const [checkingIp, setCheckingIp] = useState(false)

  const handleRename = () => {
    const trimmed = displayName.trim()
    if (!trimmed || trimmed === exit.displayName) return
    void onSaveExit({ ...exit, displayName: trimmed })
  }

  const handleTierMode = (mode: RelayTierMode) => {
    if (mode !== exit.relayPool.tierMode) {
      void onSaveExit(
        switchExitTierMode(exit, mode, subscriptions, customGroups),
      )
    }
  }

  const handleDirectPolicy = (policy: DirectToExitPolicy) => {
    void onSaveExit({ ...exit, directToExit: policy })
  }

  const handleCheckIp = async () => {
    setCheckingIp(true)
    setIpCheckError(null)
    try {
      const outcome = await onVerifyIp(exit.id)
      if (outcome.ok) setIpCheck(outcome.result)
      else setIpCheckError(outcome.error)
    } finally {
      setCheckingIp(false)
    }
  }

  const hasManual =
    exit.manualRoute.edges.length > 0 ||
    exit.manualRoute.primary !== null ||
    exit.manualRoute.backups.length > 0

  return (
    <div className="flex min-w-0 flex-col gap-4 p-4 text-xs">
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-1.5">
            <Lock className="h-3.5 w-3.5 shrink-0 text-primary" />
            <span className="font-semibold text-foreground">
              {t.inspectorTitle}
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <Badge variant="outline">{exit.id}</Badge>
            <Button
              size="icon"
              variant="ghost"
              className="h-6 w-6"
              onClick={onToggleCollapse}
              title={t.inspectorCollapseTip}
            >
              <PanelRightClose className="h-3.5 w-3.5" />
            </Button>
          </div>
        </div>
        <div className="flex gap-1.5">
          <Input
            value={displayName}
            onChange={(e) => setDisplayName(e.target.value)}
            className="h-8 min-w-0 flex-1 text-xs"
          />
          <Button
            size="sm"
            variant="outline"
            disabled={saving || displayName.trim() === exit.displayName}
            onClick={handleRename}
          >
            {t.inspectorRenameBtn}
          </Button>
        </div>
        <p className="break-all text-[11px] text-muted-foreground">
          {t.inspectorExitNodePrefix}
          {exit.exitNode.displayName} (
          {exit.exitNode.entryDomain || t.inspectorDirectLabel})
        </p>
      </div>

      <Separator />

      <ExitPoolSettings
        tierMode={exit.relayPool.tierMode}
        maxHops={exit.relayPool.maxHops}
        autoMaxHops={exit.relayPool.autoMaxHops}
        directToExit={exit.directToExit}
        strictManualOnly={exit.manualRoute.strictManualOnly}
        paused={exit.paused}
        onTierModeChange={handleTierMode}
        onMaxHopsChange={(hops) => {
          void onSaveExit(setExitMaxHops(exit, hops))
        }}
        onAutoMaxHopsChange={(hops) => {
          void onSaveExit(setExitAutoMaxHops(exit, hops))
        }}
        onDirectPolicyChange={handleDirectPolicy}
        onStrictManualChange={(checked) => {
          void onSaveExit({
            ...exit,
            manualRoute: {
              ...exit.manualRoute,
              strictManualOnly: checked,
            },
          })
        }}
        onTogglePause={(checked) => {
          void onTogglePause(exit.id, checked)
        }}
      />

      <Separator />

      <ExitTelemetrySection
        saving={saving}
        hasManual={hasManual}
        exitNodeName={exit.exitNode.displayName}
        telemetry={telemetry}
        perExitUsedBytes={exitUsedBytes}
        perExitLimitBytes={budget?.perExitLimitBytes ?? 50 * 1024 * 1024}
        ipCheck={ipCheck}
        ipCheckError={ipCheckError}
        checkingIp={checkingIp}
        onResetManual={() => {
          void onSaveExit({
            ...exit,
            manualRoute: {
              ...exit.manualRoute,
              primary: null,
              backups: [],
              edges: [],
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
  collapsed,
  onToggleCollapse,
  exit,
  saving,
  onSaveExit,
  onTogglePause,
  onVerifyIp,
  onDeleteExit,
}: ExitInspectorProps) {
  const t = useT()

  if (collapsed) {
    return (
      <aside className="flex h-full w-10 shrink-0 flex-col items-center border-l border-border bg-card py-3">
        <Button
          size="icon"
          variant="ghost"
          className="h-6 w-6"
          onClick={onToggleCollapse}
          title={t.inspectorExpandTip}
        >
          <PanelRightOpen className="h-4 w-4" />
        </Button>
        <span className="mt-3 text-[11px] font-medium text-muted-foreground [writing-mode:vertical-rl]">
          {t.inspectorTitle}
        </span>
      </aside>
    )
  }

  return (
    <aside className="flex h-full w-[384px] shrink-0 flex-col border-l border-border bg-card">
      <ScrollArea className="min-h-0 flex-1">
        {exit ? (
          <ExitInspectorForm
            key={exit.id}
            exit={exit}
            saving={saving}
            onToggleCollapse={onToggleCollapse}
            onSaveExit={onSaveExit}
            onTogglePause={onTogglePause}
            onVerifyIp={onVerifyIp}
            onDeleteExit={onDeleteExit}
          />
        ) : (
          <div className="flex flex-col gap-2 p-4 text-xs text-muted-foreground">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-foreground">
                {t.inspectorTitle}
              </span>
              <Button
                size="icon"
                variant="ghost"
                className="h-6 w-6"
                onClick={onToggleCollapse}
                title={t.inspectorCollapseTip}
              >
                <PanelRightClose className="h-3.5 w-3.5" />
              </Button>
            </div>
            <p>{t.inspectorEmptyHint}</p>
          </div>
        )}
      </ScrollArea>
    </aside>
  )
}
