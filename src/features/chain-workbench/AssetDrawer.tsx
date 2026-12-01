import { Search } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'
import { SubscriptionAssetBlock } from '@/features/chain-workbench/SubscriptionAssetBlock'

interface AssetDrawerProps {
  width: number
  subscriptions: SubscriptionSummary[]
  selectedExit: ChainExit | null
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleExclude: (tier: 1 | 2, sourceKey: string, fingerprint: string) => void
}

export function AssetDrawer({
  width,
  subscriptions,
  selectedExit,
  onAddRelay,
  onCreateExit,
  onToggleExclude,
}: AssetDrawerProps) {
  const [query, setQuery] = useState('')

  return (
    <aside
      style={{ width }}
      className="flex h-full shrink-0 flex-col border-r border-border bg-card"
    >
      <div className="border-b border-border p-3">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-xs font-semibold text-foreground">
            机场与节点资产池
          </h2>
          <Badge variant="outline">{subscriptions.length} 个源</Badge>
        </div>
        <p className="mt-0.5 text-[11px] text-muted-foreground">
          拖拽胶囊或物理节点到画布泳道，或点击快捷加入
        </p>
        <div className="relative mt-2.5">
          <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted-foreground" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索节点、分组或域名…"
            className="h-8 pl-8 text-xs"
          />
        </div>
      </div>
      <ScrollArea className="min-h-0 flex-1 p-3">
        {subscriptions.length === 0 ? (
          <p className="text-xs text-muted-foreground">
            尚未导入或解析任何订阅配置，请先前往「订阅资产池」导入机场。
          </p>
        ) : (
          <div className="flex flex-col gap-3">
            {subscriptions.map((sub, index) => (
              <SubscriptionAssetBlock
                key={sub.sourceId}
                sub={sub}
                query={query}
                defaultExpanded={index === 0}
                selectedExit={selectedExit}
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
                onToggleExclude={onToggleExclude}
              />
            ))}
          </div>
        )}
      </ScrollArea>
    </aside>
  )
}
