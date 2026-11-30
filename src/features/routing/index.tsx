import { Layers, ShieldCheck, ShieldOff, Trash2 } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  ClaimMatch,
  ClaimTarget,
  Layer1Claim,
  Layer2Engine,
  NodeRef,
} from '@/api/chain'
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
import { BuiltinLayer2Editor } from '@/features/routing/BuiltinLayer2Editor'
import { ClaimFormDialog } from '@/features/routing/ClaimFormDialog'
import { Mode2BPanel } from '@/features/routing/Mode2BPanel'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

function formatMatchRule(matchRule: ClaimMatch): string {
  switch (matchRule.type) {
    case 'process':
      return `进程: ${matchRule.value}`
    case 'domain':
      return `域名: ${matchRule.value}`
    case 'ip':
      return `IP/CIDR: ${matchRule.value}`
    case 'servicePack':
      return `服务包: ${matchRule.value}`
  }
}

function formatClaimTarget(
  target: ClaimTarget,
  chainExits: ChainExit[],
): string {
  if (target.kind === 'chainExit') {
    const found = chainExits.find((e) => e.id === target.exit_id)
    return found
      ? `固定出口 · ${found.displayName}`
      : `固定出口 · ${target.exit_id}`
  }
  return `普通节点 · ${target.node.displayName}`
}

export function RoutingFeature() {
  const routing = useRoutingStore((s) => s.routing)
  const saveRouting = useRoutingStore((s) => s.saveRouting)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const [saving, setSaving] = useState(false)

  if (!routing) {
    return null
  }

  const regularNodes: NodeRef[] = subscriptions.flatMap((sub) => sub.nodes)

  const handleCreateClaim = async (claim: Layer1Claim): Promise<boolean> => {
    return saveRouting({
      ...routing,
      layer1Claims: [...routing.layer1Claims, claim],
    })
  }

  const handleToggleClaim = (id: string, enabled: boolean) => {
    void saveRouting({
      ...routing,
      layer1Claims: routing.layer1Claims.map((c) =>
        c.id === id ? { ...c, enabled } : c,
      ),
    })
  }

  const handleDeleteClaim = (id: string) => {
    void saveRouting({
      ...routing,
      layer1Claims: routing.layer1Claims.filter((c) => c.id !== id),
    })
  }

  const handleSaveLayer2 = async (nextEngine: Layer2Engine) => {
    setSaving(true)
    try {
      await saveRouting({ ...routing, layer2Engine: nextEngine })
    } finally {
      setSaving(false)
    }
  }

  const builtinKey =
    routing.layer2Engine.type === 'builtin'
      ? JSON.stringify(routing.layer2Engine)
      : 'primary'

  return (
    <div className="flex flex-col gap-6">
      <div>
        <h1 className="text-lg font-semibold text-foreground">
          三层分流流水线
        </h1>
        <p className="text-xs text-muted-foreground">
          第 1 层强锁声明 → 第 2 层通用分流引擎 (Mode 2A 纯净规则) → 第 3
          层默认兜底出站
        </p>
      </div>

      <Card>
        <CardHeader className="flex flex-row items-center justify-between gap-4">
          <div>
            <CardTitle className="flex items-center gap-2">
              <ShieldCheck className="h-4 w-4 text-primary" />
              <span>第 1 层：强锁声明 (最高优先级)</span>
            </CardTitle>
            <CardDescription>
              锁定特定进程、域名、IP 或服务包至指定固定出口；支持 Fail-Closed
              故障直接阻断防 IP 泄漏
            </CardDescription>
          </div>
          <ClaimFormDialog
            chainExits={chainExits}
            regularNodes={regularNodes}
            onCreateClaim={handleCreateClaim}
          />
        </CardHeader>
        <CardContent className="flex flex-col gap-2.5">
          {routing.layer1Claims.length === 0 ? (
            <p className="rounded-md border border-dashed border-border p-4 text-center text-xs text-muted-foreground">
              暂无第 1 层强锁规则，所有未匹配规则流量将直接进入第 2 层通用引擎。
            </p>
          ) : (
            routing.layer1Claims.map((claim) => (
              <div
                key={claim.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-background/60 px-3.5 py-2.5"
              >
                <div className="flex min-w-0 flex-1 items-center gap-3">
                  <Switch
                    checked={claim.enabled}
                    onCheckedChange={(checked) =>
                      handleToggleClaim(claim.id, checked)
                    }
                  />
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium text-foreground">
                        {claim.name}
                      </span>
                      <Badge variant="outline">
                        {formatMatchRule(claim.matchRule)}
                      </Badge>
                      <Badge
                        variant={
                          claim.failPolicy === 'fail_closed'
                            ? 'destructive'
                            : 'secondary'
                        }
                      >
                        {claim.failPolicy === 'fail_closed' ? (
                          <ShieldOff className="h-3 w-3" />
                        ) : null}
                        <span>
                          {claim.failPolicy === 'fail_closed'
                            ? 'Fail-Closed (REJECT)'
                            : 'Fail-Open'}
                        </span>
                      </Badge>
                    </div>
                    <p className="mt-0.5 text-xs text-muted-foreground">
                      → {formatClaimTarget(claim.target, chainExits)}
                    </p>
                  </div>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => handleDeleteClaim(claim.id)}
                  title="删除强锁规则"
                >
                  <Trash2 className="h-4 w-4 text-muted-foreground hover:text-destructive" />
                </Button>
              </div>
            ))
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="flex flex-wrap flex-row items-center justify-between gap-4">
          <div>
            <CardTitle className="flex items-center gap-2">
              <Layers className="h-4 w-4 text-primary" />
              <span>
                {routing.layer2Engine.type === 'builtin'
                  ? '第 2 层：内置通用分流引擎 (Mode 2A)'
                  : '第 2 层：主订阅策略组兼容 (Mode 2B)'}
              </span>
            </CardTitle>
            <CardDescription>
              {routing.layer2Engine.type === 'builtin'
                ? '忽略机场自带的分流策略，完全由本软件编排直连、阻断与默认出站流水线'
                : '保留单一主订阅原 rules 与 select 分组，固定出口自动注入顶部且不破坏第 1 层强锁'}
            </CardDescription>
          </div>
          <div className="flex items-center gap-1 rounded-md border border-border bg-muted p-0.5">
            <Button
              size="sm"
              variant={
                routing.layer2Engine.type === 'builtin' ? 'default' : 'ghost'
              }
              disabled={saving}
              onClick={() => {
                if (routing.layer2Engine.type !== 'builtin') {
                  void handleSaveLayer2({
                    type: 'builtin',
                    cn_direct: true,
                    custom_direct: [],
                    custom_reject: [],
                  })
                }
              }}
            >
              Mode 2A 纯净
            </Button>
            <Button
              size="sm"
              variant={
                routing.layer2Engine.type === 'primarySubscription'
                  ? 'default'
                  : 'ghost'
              }
              disabled={saving || subscriptions.length === 0}
              onClick={() => {
                const firstSub = subscriptions[0]?.sourceId
                if (
                  firstSub &&
                  routing.layer2Engine.type !== 'primarySubscription'
                ) {
                  void handleSaveLayer2({
                    type: 'primarySubscription',
                    primary_source_id: firstSub,
                  })
                }
              }}
            >
              Mode 2B 兼容
            </Button>
          </div>
        </CardHeader>
        <CardContent>
          {routing.layer2Engine.type === 'builtin' ? (
            <BuiltinLayer2Editor
              key={builtinKey}
              engine={routing.layer2Engine}
              saving={saving}
              onSave={handleSaveLayer2}
            />
          ) : (
            <Mode2BPanel
              key={routing.layer2Engine.primary_source_id}
              primarySourceId={routing.layer2Engine.primary_source_id}
              subscriptions={subscriptions}
              saving={saving}
              onSelectPrimarySource={(sourceId) => {
                void handleSaveLayer2({
                  type: 'primarySubscription',
                  primary_source_id: sourceId,
                })
              }}
            />
          )}
        </CardContent>
      </Card>
    </div>
  )
}
