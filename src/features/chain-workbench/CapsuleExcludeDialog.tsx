import { Ban, RotateCcw, Search } from 'lucide-react'
import { useMemo, useState } from 'react'

import type {
  ChainExit,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import {
  isNodeExcludedByPatterns,
  relaySourceKey,
} from '@/features/chain-workbench/layout'
import { useNodeDelay } from '@/stores/telemetryStore'

interface CapsuleExcludeDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  exit: ChainExit | null
  tier: 1 | 2
  sourceKey: string
  subscriptions: SubscriptionSummary[]
  onSaveExclude: (tier: 1 | 2, sourceKey: string, nextExclude: string[]) => void
}

function ExcludeNodeRow({
  node,
  excluded,
  onToggle,
}: {
  node: NodeRef
  excluded: boolean
  onToggle: () => void
}) {
  const delay = useNodeDelay(node.sourceId, node.fingerprint)

  return (
    <div className="flex items-center justify-between gap-2 rounded-md border border-border bg-background/60 px-3 py-1.5 text-xs">
      <div className="min-w-0 flex-1">
        <span
          className={
            excluded
              ? 'truncate text-muted-foreground line-through'
              : 'truncate font-medium text-foreground'
          }
        >
          {node.displayName}
        </span>
        <span className="ml-2 font-mono text-[10px] text-muted-foreground">
          {delay === undefined ? '' : delay === null ? '超时' : `${delay}ms`}
        </span>
      </div>
      <Button
        size="sm"
        variant={excluded ? 'outline' : 'ghost'}
        onClick={onToggle}
      >
        {excluded ? (
          <>
            <RotateCcw className="h-3 w-3" />
            <span>恢复</span>
          </>
        ) : (
          <>
            <Ban className="h-3 w-3 text-destructive" />
            <span>排除</span>
          </>
        )}
      </Button>
    </div>
  )
}

function resolveCapsuleNodes(
  item: RelaySourceItem | undefined,
  subscriptions: SubscriptionSummary[],
): NodeRef[] {
  if (!item || item.kind === 'node') {
    return []
  }
  const sub = subscriptions.find((s) => s.sourceId === item.source_id)
  if (!sub) {
    return []
  }
  if (item.kind === 'subscription') {
    return sub.nodes
  }
  const group = sub.groups.find((g) => g.groupName === item.group_name)
  if (!group) {
    return []
  }
  const fpSet = new Set(group.memberFingerprints)
  return sub.nodes.filter((n) => fpSet.has(n.fingerprint))
}

export function CapsuleExcludeDialog({
  open,
  onOpenChange,
  exit,
  tier,
  sourceKey,
  subscriptions,
  onSaveExclude,
}: CapsuleExcludeDialogProps) {
  const [query, setQuery] = useState('')

  const item = useMemo(() => {
    if (!exit) {
      return undefined
    }
    const list =
      tier === 2 ? exit.relayPool.tier2Sources : exit.relayPool.tier1Sources
    return list.find((src) => relaySourceKey(src) === sourceKey)
  }, [exit, tier, sourceKey])

  const allNodes = useMemo(
    () => resolveCapsuleNodes(item, subscriptions),
    [item, subscriptions],
  )

  const excludePatterns =
    item && item.kind !== 'node' ? item.exclude : ([] as string[])
  const lower = query.trim().toLowerCase()
  const filteredNodes = allNodes.filter((n) =>
    lower === ''
      ? true
      : n.displayName.toLowerCase().includes(lower) ||
        n.entryDomain.toLowerCase().includes(lower),
  )

  const capsuleTitle =
    item?.kind === 'subscription'
      ? `整包订阅 · ${item.label}`
      : item?.kind === 'group'
        ? `分组胶囊 · ${item.group_name}`
        : '中继包节点管理'

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 text-sm">
            <span>{capsuleTitle}</span>
            <Badge variant="outline">{allNodes.length} 节点</Badge>
          </DialogTitle>
          <DialogDescription>
            从该中继包中精准排除或恢复单个物理节点（不影响原订阅配置）。
          </DialogDescription>
        </DialogHeader>

        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted-foreground" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索节点名称或域名…"
              className="h-8 pl-8 text-xs"
            />
          </div>
          {excludePatterns.length > 0 && (
            <Button
              size="sm"
              variant="outline"
              onClick={() => onSaveExclude(tier, sourceKey, [])}
            >
              全部恢复
            </Button>
          )}
        </div>

        <div className="flex max-h-80 flex-col gap-1.5 overflow-y-auto pr-1">
          {filteredNodes.length === 0 ? (
            <p className="py-4 text-center text-xs text-muted-foreground">
              没有匹配的节点
            </p>
          ) : (
            filteredNodes.map((node) => {
              const excluded = isNodeExcludedByPatterns(node, excludePatterns)
              const fpToken = `fp:${node.fingerprint}`
              return (
                <ExcludeNodeRow
                  key={`${node.sourceId}:${node.fingerprint}`}
                  node={node}
                  excluded={excluded}
                  onToggle={() => {
                    const nextExclude = excluded
                      ? excludePatterns.filter(
                          (pat) =>
                            pat !== fpToken &&
                            !node.displayName
                              .toLowerCase()
                              .includes(pat.trim().toLowerCase()),
                        )
                      : [...excludePatterns, fpToken]
                    onSaveExclude(tier, sourceKey, nextExclude)
                  }}
                />
              )
            })
          )}
        </div>
      </DialogContent>
    </Dialog>
  )
}
