import { RotateCcw, Search } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'

import type {
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { CustomProxyGroupsSection } from '@/components/CustomProxyGroupsSection'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'
import { SubscriptionAssetBlock } from '@/features/chain-workbench/SubscriptionAssetBlock'
import { useT } from '@/locales/messages'
import { useTelemetryStore } from '@/stores/telemetryStore'

interface AssetDrawerProps {
  width: number
  subscriptions: SubscriptionSummary[]
  relayPool: RelayPoolConfig
  subscriptionExcludedNodes: string[]
  excludedRelayNodes: string[]
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleGlobalExclude: (
    sourceId: string,
    fingerprint: string,
  ) => Promise<boolean>
  onRestoreAllGlobalExcludes: () => Promise<boolean>
}

export function AssetDrawer({
  width,
  subscriptions,
  relayPool,
  subscriptionExcludedNodes,
  excludedRelayNodes,
  onAddRelay,
  onCreateExit,
  onToggleGlobalExclude,
  onRestoreAllGlobalExcludes,
}: AssetDrawerProps) {
  const t = useT()
  const [query, setQuery] = useState('')
  const subExcludedSet = useMemo(
    () => new Set(subscriptionExcludedNodes),
    [subscriptionExcludedNodes],
  )
  const workbenchExcludedSet = useMemo(
    () => new Set(excludedRelayNodes),
    [excludedRelayNodes],
  )
  const maybeAutoProbeNodes = useTelemetryStore((s) => s.maybeAutoProbeNodes)
  const { visibleDrawerRemovedCount, visibleActiveNodes } = useMemo(() => {
    let count = 0
    const active: NodeRef[] = []
    for (const sub of subscriptions) {
      for (const n of sub.nodes) {
        const tok = `${n.sourceId}:${n.fingerprint}`
        if (subExcludedSet.has(tok)) continue
        if (workbenchExcludedSet.has(tok)) count += 1
        else active.push(n)
      }
    }
    return { visibleDrawerRemovedCount: count, visibleActiveNodes: active }
  }, [subExcludedSet, subscriptions, workbenchExcludedSet])

  useEffect(() => {
    if (visibleActiveNodes.length === 0) return
    const timer = window.setTimeout(() => {
      void maybeAutoProbeNodes(visibleActiveNodes)
    }, 800)
    const onFocus = () => {
      void maybeAutoProbeNodes(visibleActiveNodes)
    }
    window.addEventListener('focus', onFocus)
    return () => {
      window.clearTimeout(timer)
      window.removeEventListener('focus', onFocus)
    }
  }, [maybeAutoProbeNodes, visibleActiveNodes])

  return (
    <aside
      style={{ width }}
      className="flex h-full shrink-0 flex-col border-r border-border bg-card"
    >
      <div className="border-b border-border p-3">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-xs font-semibold text-foreground">
            {t.assetPoolTitle}
          </h2>
          <Badge variant="outline">
            {subscriptions.length}
            {t.assetPoolSourcesSuffix}
          </Badge>
        </div>
        <p className="mt-0.5 text-[11px] text-muted-foreground">
          {t.assetPoolSubtitle}
        </p>
        <div className="relative mt-2.5">
          <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted-foreground" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.assetSearchPlaceholder}
            className="h-8 pl-8 text-xs"
          />
        </div>
        {visibleDrawerRemovedCount > 0 && (
          <div className="mt-2 flex items-center justify-between gap-2 rounded-md border border-border bg-muted/40 px-2.5 py-1 text-[11px] text-muted-foreground">
            <span>
              {t.assetRemovedPrefix}
              {visibleDrawerRemovedCount}
              {t.assetRemovedSuffix}
            </span>
            <Button
              size="sm"
              variant="ghost"
              className="h-6 px-2 text-[11px]"
              onClick={() => {
                void onRestoreAllGlobalExcludes()
              }}
            >
              <RotateCcw className="h-3 w-3" />
              <span>{t.assetRestoreAll}</span>
            </Button>
          </div>
        )}
      </div>
      <ScrollArea className="min-h-0 flex-1 p-3">
        <div className="flex flex-col gap-3">
          <CustomProxyGroupsSection compact />
          {subscriptions.length === 0 ? (
            <p className="text-xs text-muted-foreground">{t.assetEmptyTip}</p>
          ) : (
            subscriptions.map((sub, index) => (
              <SubscriptionAssetBlock
                key={sub.sourceId}
                sub={sub}
                query={query}
                defaultExpanded={index === 0}
                relayPool={relayPool}
                subExcludedSet={subExcludedSet}
                workbenchExcludedSet={workbenchExcludedSet}
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
                onToggleGlobalExclude={onToggleGlobalExclude}
              />
            ))
          )}
        </div>
      </ScrollArea>
    </aside>
  )
}
