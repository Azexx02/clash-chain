import { Gauge, Globe, Layers, Lock, RefreshCw, Wifi } from 'lucide-react'

import type { NodeRef, OutboundTarget } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import { ExitStatusCard } from '@/features/home/ExitStatusCard'
import { IpInfoCard } from '@/features/home/IpInfoCard'
import { ProxyGroupsSection } from '@/features/home/ProxyGroupsSection'
import { RegularNodeTile } from '@/features/home/RegularNodeTile'
import { TrafficStatsCard } from '@/features/home/TrafficStatsCard'
import {
  canToggleTun,
  getTunAvailability,
  getTunHomeDescKey,
} from '@/features/settings/serviceState'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useServiceStore } from '@/stores/serviceStore'
import { useExitTelemetry, useTelemetryStore } from '@/stores/telemetryStore'
import { useTopologyStore } from '@/stores/topologyStore'

function isSameOutbound(a: OutboundTarget, b: OutboundTarget): boolean {
  if (a.kind !== b.kind) {
    return false
  }
  if (a.kind === 'chainExit' && b.kind === 'chainExit') {
    return a.exit_id === b.exit_id
  }
  if (a.kind === 'customGroup' && b.kind === 'customGroup') {
    return a.group_id === b.group_id
  }
  if (a.kind === 'regularNode' && b.kind === 'regularNode') {
    return (
      a.node.sourceId === b.node.sourceId &&
      a.node.fingerprint === b.node.fingerprint
    )
  }
  return true
}

export function HomeFeature() {
  const t = useT()
  const routing = useRoutingStore((s) => s.routing)
  const verge = useRoutingStore((s) => s.verge)
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const clashInfo = useRoutingStore((s) => s.clashInfo)
  const vergePatching = useRoutingStore((s) => s.vergePatching)
  const switchMode = useRoutingStore((s) => s.switchMode)
  const switchOutbound = useRoutingStore((s) => s.switchOutbound)
  const patchVerge = useRoutingStore((s) => s.patchVerge)

  const serviceWorking =
    useServiceStore((s) => s.opState.status === 'working') ||
    Boolean(runtimeState?.opInFlight)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const customGroups = useTopologyStore((s) => s.customGroups)
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const subscriptionExcludedNodes = useTopologyStore(
    (s) => s.subscriptionExcludedNodes,
  )
  const batchTesting = useTelemetryStore((s) => s.batchTesting)
  const probeError = useTelemetryStore((s) => s.probeError)
  const probeNodes = useTelemetryStore((s) => s.probeNodes)

  const isGlobal = routing?.mode === 'global'
  const activeTarget = routing
    ? isGlobal
      ? routing.globalOutbound
      : routing.defaultOutbound
    : null
  const activeExitId =
    activeTarget?.kind === 'chainExit' ? activeTarget.exit_id : ''
  const currentExitTelemetry = useExitTelemetry(activeExitId)

  if (!routing) {
    return null
  }

  const tunAvailability = getTunAvailability(runtimeState, serviceWorking)
  const tunToggleAllowed = canToggleTun(
    runtimeState,
    serviceWorking || vergePatching,
    verge?.enable_tun_mode === true,
  )

  const currentTarget = isGlobal
    ? routing.globalOutbound
    : routing.defaultOutbound
  const knownExitIp =
    currentExitTelemetry?.observedExitIp ??
    currentExitTelemetry?.baselineExitIp ??
    null
  const outboundKey = [
    routing.mode,
    JSON.stringify(currentTarget),
    runtimeState?.mode ?? '',
    knownExitIp ?? '',
    verge?.verge_mixed_port ?? clashInfo?.mixed_port ?? '',
  ].join('|')
  const excludedSet = new Set(subscriptionExcludedNodes)
  const regularNodes: Array<{ label: string; node: NodeRef }> = []
  for (const sub of subscriptions) {
    for (const node of sub.nodes) {
      if (excludedSet.has(`${node.sourceId}:${node.fingerprint}`)) continue
      regularNodes.push({ label: sub.label, node })
    }
  }

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            {t.homeTitle}
          </h1>
          <p className="text-xs text-muted-foreground">
            {t.homeDescPrefix}
            {clashInfo?.mixed_port ?? 7897}
            {t.homeDescMid}
            {routing.layer1Claims.filter((c) => c.enabled).length}
            {t.homeDescClaimsSuffix}
          </p>
        </div>

        <div className="flex items-center gap-1 rounded-lg border border-border bg-muted p-1">
          <Button
            size="sm"
            variant={!isGlobal ? 'default' : 'ghost'}
            onClick={() => {
              void switchMode('rule')
            }}
          >
            <Layers className="h-3.5 w-3.5" />
            <span>{t.ruleMode}</span>
          </Button>
          <Button
            size="sm"
            variant={isGlobal ? 'default' : 'ghost'}
            onClick={() => {
              void switchMode('global')
            }}
          >
            <Globe className="h-3.5 w-3.5" />
            <span>{t.globalMode}</span>
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card>
          <CardHeader className="flex-row items-center justify-between space-y-0 pb-2">
            <div>
              <CardTitle>{t.sysProxyTitle}</CardTitle>
              <CardDescription>{t.sysProxyDesc}</CardDescription>
            </div>
            <Switch
              checked={verge?.enable_system_proxy === true}
              disabled={vergePatching}
              onCheckedChange={(checked) => {
                void patchVerge({ enable_system_proxy: checked })
              }}
            />
          </CardHeader>
        </Card>

        <Card>
          <CardHeader className="flex-row items-center justify-between space-y-0 pb-2">
            <div>
              <CardTitle>{t.tunTitle}</CardTitle>
              <CardDescription>
                {t[getTunHomeDescKey(tunAvailability)]}
              </CardDescription>
            </div>
            <Switch
              checked={verge?.enable_tun_mode === true}
              disabled={!tunToggleAllowed}
              onCheckedChange={(checked) => {
                void patchVerge({ enable_tun_mode: checked })
              }}
            />
          </CardHeader>
        </Card>
      </div>

      <IpInfoCard outboundKey={outboundKey} knownExitIp={knownExitIp} />

      <TrafficStatsCard />

      <section className="flex flex-col gap-3">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Lock className="h-4 w-4 text-primary" />
            <h2 className="text-sm font-semibold text-foreground">
              {isGlobal ? t.homeGlobalL3Title : t.homeL3Title}
            </h2>
          </div>
          <Badge variant="outline">
            {t.homeExitCountPrefix}
            {chainExits.length}
            {t.homeExitCountSuffix}
          </Badge>
        </div>

        {chainExits.length === 0 ? (
          <Card>
            <CardContent className="flex items-center justify-between p-5 text-xs text-muted-foreground">
              <span>{t.homeNoExitsTip}</span>
            </CardContent>
          </Card>
        ) : (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {chainExits.map((exit) => {
              const target: OutboundTarget = {
                kind: 'chainExit',
                exit_id: exit.id,
              }
              return (
                <ExitStatusCard
                  key={exit.id}
                  exit={exit}
                  selected={isSameOutbound(currentTarget, target)}
                  onSelect={() => {
                    void switchOutbound(target)
                  }}
                />
              )
            })}
          </div>
        )}
      </section>

      <ProxyGroupsSection
        customGroups={customGroups}
        currentTarget={currentTarget}
        onSelect={(target) => {
          void switchOutbound(target)
        }}
      />

      <section className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Wifi className="h-4 w-4 text-muted-foreground" />
            <h2 className="text-sm font-semibold text-foreground">
              {t.homeRegularTitle}
            </h2>
          </div>
          <Button
            size="sm"
            variant="outline"
            disabled={batchTesting || regularNodes.length === 0}
            onClick={() => {
              void probeNodes(regularNodes.map((item) => item.node))
            }}
          >
            {batchTesting ? (
              <RefreshCw className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Gauge className="h-3.5 w-3.5" />
            )}
            <span>
              {batchTesting ? t.homeBatchTesting : t.homeBatchDelayBtn}
            </span>
          </Button>
        </div>

        {probeError && (
          <div className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-1.5 text-xs text-destructive">
            {t.homeProbeFailedPrefix}
            {probeError}
          </div>
        )}

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
          <button
            type="button"
            onClick={() => {
              void switchOutbound({ kind: 'direct' })
            }}
            className={cn(
              'flex items-center justify-between rounded-lg border bg-card px-3.5 py-2.5 text-left text-xs transition-colors',
              currentTarget.kind === 'direct'
                ? 'border-primary ring-1 ring-primary'
                : 'border-border hover:border-primary/50',
            )}
          >
            <span className="font-medium text-foreground">
              {t.homeDirectItemLabel}
            </span>
            <Badge variant="secondary">{t.homeBuiltinBadge}</Badge>
          </button>

          {regularNodes.map(({ label, node }) => {
            const target: OutboundTarget = { kind: 'regularNode', node }
            const selected = isSameOutbound(currentTarget, target)
            return (
              <RegularNodeTile
                key={`${node.sourceId}:${node.fingerprint}`}
                label={label}
                node={node}
                selected={selected}
                onSelect={() => {
                  void switchOutbound(target)
                }}
              />
            )
          })}
        </div>
      </section>
    </div>
  )
}
