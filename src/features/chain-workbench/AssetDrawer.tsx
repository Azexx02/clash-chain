import { FolderTree, Lock, Package, Plus, Search, Server } from 'lucide-react'
import { type DragEvent, useMemo, useState } from 'react'

import type {
  ChainExit,
  GroupCapsuleSummary,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'

export const WORKBENCH_DND_MIME = 'application/clash-chain-asset'

export type WorkbenchDragPayload =
  | { kind: 'node'; node: NodeRef }
  | { kind: 'group'; sourceId: string; groupName: string }
  | { kind: 'subscription'; sourceId: string; label: string }

function startAssetDrag(
  event: DragEvent<HTMLElement>,
  payload: WorkbenchDragPayload,
): void {
  event.dataTransfer.setData(WORKBENCH_DND_MIME, JSON.stringify(payload))
  event.dataTransfer.effectAllowed = 'copy'
}

interface AssetDrawerProps {
  subscriptions: SubscriptionSummary[]
  selectedExit: ChainExit | null
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
}

function SubscriptionAssetBlock({
  sub,
  query,
  splitMode,
  canAddRelay,
  onAddRelay,
  onCreateExit,
}: {
  sub: SubscriptionSummary
  query: string
  splitMode: boolean
  canAddRelay: boolean
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
}) {
  const lower = query.trim().toLowerCase()
  const filteredGroups = useMemo(
    () =>
      sub.groups.filter((g) =>
        lower === '' ? true : g.groupName.toLowerCase().includes(lower),
      ),
    [sub.groups, lower],
  )
  const filteredNodes = useMemo(
    () =>
      sub.nodes.filter((n) =>
        lower === ''
          ? true
          : n.displayName.toLowerCase().includes(lower) ||
            n.entryDomain.toLowerCase().includes(lower),
      ),
    [sub.nodes, lower],
  )

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-border bg-background/60 p-2.5">
      <div
        draggable
        onDragStart={(e) =>
          startAssetDrag(e, {
            kind: 'subscription',
            sourceId: sub.sourceId,
            label: sub.label,
          })
        }
        className="flex cursor-grab items-center justify-between gap-2 active:cursor-grabbing"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <Package className="h-3.5 w-3.5 shrink-0 text-primary" />
          <span className="truncate text-xs font-semibold text-foreground">
            {sub.label}
          </span>
        </div>
        <Button
          size="sm"
          variant="outline"
          disabled={!canAddRelay}
          onClick={() =>
            onAddRelay(1, {
              kind: 'subscription',
              source_id: sub.sourceId,
              label: sub.label,
              exclude: [],
            })
          }
        >
          +整包中继
        </Button>
      </div>

      {filteredGroups.map((group: GroupCapsuleSummary) => (
        <div
          key={`${group.sourceId}:${group.groupName}`}
          draggable
          onDragStart={(e) =>
            startAssetDrag(e, {
              kind: 'group',
              sourceId: group.sourceId,
              groupName: group.groupName,
            })
          }
          className="flex cursor-grab items-center justify-between gap-2 rounded-md border border-primary/25 bg-primary/5 px-2 py-1.5 text-xs active:cursor-grabbing"
        >
          <div className="flex min-w-0 items-center gap-1.5">
            <FolderTree className="h-3.5 w-3.5 shrink-0 text-primary" />
            <span className="truncate text-foreground">{group.groupName}</span>
            <Badge variant="outline">{group.memberFingerprints.length}</Badge>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <Button
              size="sm"
              variant="ghost"
              disabled={!canAddRelay}
              onClick={() =>
                onAddRelay(1, {
                  kind: 'group',
                  source_id: group.sourceId,
                  group_name: group.groupName,
                  exclude: [],
                })
              }
            >
              {splitMode ? '+1级' : '+中继'}
            </Button>
            {splitMode && (
              <Button
                size="sm"
                variant="ghost"
                disabled={!canAddRelay}
                onClick={() =>
                  onAddRelay(2, {
                    kind: 'group',
                    source_id: group.sourceId,
                    group_name: group.groupName,
                    exclude: [],
                  })
                }
              >
                +2级
              </Button>
            )}
          </div>
        </div>
      ))}

      <div className="flex flex-col gap-1">
        {filteredNodes.map((node) => (
          <div
            key={`${node.sourceId}:${node.fingerprint}`}
            draggable
            onDragStart={(e) => startAssetDrag(e, { kind: 'node', node })}
            className="flex cursor-grab items-center justify-between gap-1.5 rounded-md border border-border bg-card px-2 py-1.5 text-xs active:cursor-grabbing"
          >
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5">
                <Server className="h-3 w-3 shrink-0 text-muted-foreground" />
                <span className="truncate font-medium text-foreground">
                  {node.displayName}
                </span>
              </div>
              <p className="truncate pl-4.5 text-[10px] text-muted-foreground">
                {node.entryDomain || node.fingerprint.slice(0, 10)}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <Button
                size="sm"
                variant="ghost"
                disabled={!canAddRelay}
                title="加入中继泳道"
                onClick={() => onAddRelay(1, { kind: 'node', node })}
              >
                <Plus className="h-3 w-3" />
                <span>{splitMode ? '1级' : '中继'}</span>
              </Button>
              {splitMode && (
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={!canAddRelay}
                  title="加入 2 级中继泳道"
                  onClick={() => onAddRelay(2, { kind: 'node', node })}
                >
                  <span>2级</span>
                </Button>
              )}
              <Button
                size="sm"
                variant="outline"
                title="创建为固定出口"
                onClick={() => onCreateExit(node)}
              >
                <Lock className="h-3 w-3" />
              </Button>
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}

export function AssetDrawer({
  subscriptions,
  selectedExit,
  onAddRelay,
  onCreateExit,
}: AssetDrawerProps) {
  const [query, setQuery] = useState('')
  const splitMode = selectedExit?.relayPool.tierMode === 'split2_tier'

  return (
    <aside className="flex h-full w-72 shrink-0 flex-col border-r border-border bg-card">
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
            尚未导入或解析任何订阅配置，请先前往「订阅与节点」导入机场。
          </p>
        ) : (
          <div className="flex flex-col gap-3">
            {subscriptions.map((sub) => (
              <SubscriptionAssetBlock
                key={sub.sourceId}
                sub={sub}
                query={query}
                splitMode={splitMode}
                canAddRelay={selectedExit !== null}
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
              />
            ))}
          </div>
        )}
      </ScrollArea>
    </aside>
  )
}
