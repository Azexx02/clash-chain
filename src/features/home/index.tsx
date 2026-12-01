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
import { RegularNodeTile } from '@/features/home/RegularNodeTile'
import { cn } from '@/lib/utils'
import { useRoutingStore } from '@/stores/routingStore'
import { useTelemetryStore } from '@/stores/telemetryStore'
import { useTopologyStore } from '@/stores/topologyStore'

function isSameOutbound(a: OutboundTarget, b: OutboundTarget): boolean {
  if (a.kind !== b.kind) {
    return false
  }
  if (a.kind === 'chainExit' && b.kind === 'chainExit') {
    return a.exit_id === b.exit_id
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
  const routing = useRoutingStore((s) => s.routing)
  const verge = useRoutingStore((s) => s.verge)
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const clashInfo = useRoutingStore((s) => s.clashInfo)
  const switchMode = useRoutingStore((s) => s.switchMode)
  const switchOutbound = useRoutingStore((s) => s.switchOutbound)
  const patchVerge = useRoutingStore((s) => s.patchVerge)

  const chainExits = useTopologyStore((s) => s.chainExits)
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const batchTesting = useTelemetryStore((s) => s.batchTesting)
  const probeError = useTelemetryStore((s) => s.probeError)
  const probeNodes = useTelemetryStore((s) => s.probeNodes)

  if (!routing) {
    return null
  }

  const isGlobal = routing.mode === 'global'
  const currentTarget = isGlobal
    ? routing.globalOutbound
    : routing.defaultOutbound
  const regularNodes: Array<{ label: string; node: NodeRef }> = []
  for (const sub of subscriptions) {
    for (const node of sub.nodes) {
      regularNodes.push({ label: sub.label, node })
    }
  }

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            默认出站与路由模式
          </h1>
          <p className="text-xs text-muted-foreground">
            严格固定对外出口 IP · 混合端口 {clashInfo?.mixed_port ?? 7897} ·{' '}
            {routing.layer1Claims.filter((c) => c.enabled).length} 条第 1 层强锁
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
            <span>规则模式</span>
          </Button>
          <Button
            size="sm"
            variant={isGlobal ? 'default' : 'ghost'}
            onClick={() => {
              void switchMode('global')
            }}
          >
            <Globe className="h-3.5 w-3.5" />
            <span>全局模式</span>
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card>
          <CardHeader className="flex-row items-center justify-between space-y-0 pb-2">
            <div>
              <CardTitle>系统代理</CardTitle>
              <CardDescription>
                接管常规浏览器与桌面客户端 HTTP/SOCKS 流量
              </CardDescription>
            </div>
            <Switch
              checked={verge?.enable_system_proxy === true}
              onCheckedChange={(checked) => {
                void patchVerge({ enable_system_proxy: checked })
              }}
            />
          </CardHeader>
        </Card>

        <Card>
          <CardHeader className="flex-row items-center justify-between space-y-0 pb-2">
            <div>
              <CardTitle>TUN 虚拟网卡</CardTitle>
              <CardDescription>
                {runtimeState?.tunCapable
                  ? '内核具备 TUN 权限，可接管非代理敏感进程'
                  : '当前以普通侧车模式运行，TUN 需管理员或服务模式'}
              </CardDescription>
            </div>
            <Switch
              checked={verge?.enable_tun_mode === true}
              onCheckedChange={(checked) => {
                void patchVerge({ enable_tun_mode: checked })
              }}
            />
          </CardHeader>
        </Card>
      </div>

      <section className="flex flex-col gap-3">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Lock className="h-4 w-4 text-primary" />
            <h2 className="text-sm font-semibold text-foreground">
              {isGlobal
                ? '全局模式出站（GLOBAL）— 固定链式出口'
                : '第 3 层默认出口 — 固定链式出口'}
            </h2>
          </div>
          <Badge variant="outline">共 {chainExits.length} 个固定出口</Badge>
        </div>

        {chainExits.length === 0 ? (
          <Card>
            <CardContent className="flex items-center justify-between p-5 text-xs text-muted-foreground">
              <span>
                尚未创建固定链式出口。请前往「链式工作台」将出口节点拖入出口区。
              </span>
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

      <section className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Wifi className="h-4 w-4 text-muted-foreground" />
            <h2 className="text-sm font-semibold text-foreground">
              常规节点与直连（与固定出口平权切换）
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
            <span>{batchTesting ? '测速中…' : '一键测速'}</span>
          </Button>
        </div>

        {probeError && (
          <div className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-1.5 text-xs text-destructive">
            测速失败：{probeError}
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
              DIRECT（本地直连）
            </span>
            <Badge variant="secondary">内置</Badge>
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
