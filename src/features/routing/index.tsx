import { Layers, ShieldCheck, ShieldOff, Trash2 } from 'lucide-react'
import { useState } from 'react'

import type {
  ClaimMatch,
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
import { formatClaimTarget } from '@/features/routing/claimTargetHelpers'
import { type MessageMap, useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

function formatMatchRule(matchRule: ClaimMatch, t: MessageMap): string {
  switch (matchRule.type) {
    case 'process':
      return `${t.matchProcess}${matchRule.value}`
    case 'domain':
      return `${t.matchDomain}${matchRule.value}`
    case 'ip':
      return `${t.matchIp}${matchRule.value}`
    case 'servicePack':
      return `${t.matchServicePack}${matchRule.value}`
  }
}

export function RoutingFeature() {
  const t = useT()
  const routing = useRoutingStore((s) => s.routing)
  const saveRouting = useRoutingStore((s) => s.saveRouting)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const customGroups = useTopologyStore((s) => s.customGroups)
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const subscriptionExcludedNodes = useTopologyStore(
    (s) => s.subscriptionExcludedNodes,
  )
  const [saving, setSaving] = useState(false)

  if (!routing) {
    return null
  }

  const excludedSet = new Set(subscriptionExcludedNodes)
  const regularNodes: NodeRef[] = subscriptions.flatMap((sub) =>
    sub.nodes.filter((n) => !excludedSet.has(`${n.sourceId}:${n.fingerprint}`)),
  )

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

  return (
    <div className="flex flex-col gap-6">
      <div>
        <h1 className="text-lg font-semibold text-foreground">
          {t.routingTitle}
        </h1>
        <p className="text-xs text-muted-foreground">{t.routingSubtitle}</p>
      </div>

      <Card>
        <CardHeader className="flex flex-row items-center justify-between gap-4">
          <div>
            <CardTitle className="flex items-center gap-2">
              <ShieldCheck className="h-4 w-4 text-primary" />
              <span>{t.layer1Title}</span>
            </CardTitle>
            <CardDescription>{t.layer1Desc}</CardDescription>
          </div>
          <ClaimFormDialog
            chainExits={chainExits}
            customGroups={customGroups}
            subscriptions={subscriptions}
            excludedSet={excludedSet}
            regularNodes={regularNodes}
            onCreateClaim={handleCreateClaim}
          />
        </CardHeader>
        <CardContent className="flex flex-col gap-2.5">
          {routing.layer1Claims.length === 0 ? (
            <p className="rounded-md border border-dashed border-border p-4 text-center text-xs text-muted-foreground">
              {t.noClaimsTip}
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
                        {formatMatchRule(claim.matchRule, t)}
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
                      →{' '}
                      {formatClaimTarget(
                        claim.target,
                        chainExits,
                        customGroups,
                        subscriptions,
                        t,
                      )}
                    </p>
                  </div>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => handleDeleteClaim(claim.id)}
                  title={t.deleteClaimTip}
                >
                  <Trash2 className="h-4 w-4 text-muted-foreground hover:text-destructive" />
                </Button>
              </div>
            ))
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            <Layers className="h-4 w-4 text-primary" />
            <span>{t.layer2Title}</span>
          </CardTitle>
          <CardDescription>{t.layer2Desc}</CardDescription>
        </CardHeader>
        <CardContent>
          <BuiltinLayer2Editor
            key={JSON.stringify(routing.layer2Engine)}
            engine={routing.layer2Engine}
            chainExits={chainExits}
            customGroups={customGroups}
            subscriptions={subscriptions}
            excludedSet={excludedSet}
            regularNodes={regularNodes}
            saving={saving}
            onSave={handleSaveLayer2}
          />
        </CardContent>
      </Card>
    </div>
  )
}
