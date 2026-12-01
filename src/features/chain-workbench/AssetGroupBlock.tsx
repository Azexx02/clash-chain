import {
  Ban,
  ChevronDown,
  ChevronRight,
  FolderTree,
  Lock,
  Plus,
  RotateCcw,
  Server,
} from 'lucide-react'
import { memo, useState } from 'react'

import type {
  ChainExit,
  GroupCapsuleSummary,
  NodeRef,
  RelaySourceItem,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { startAssetDrag } from '@/features/chain-workbench/dnd'
import { isNodeExcludedByPatterns } from '@/features/chain-workbench/layout'
import { findPlacedCapsule } from '@/features/chain-workbench/swimlaneItems'
import { cn } from '@/lib/utils'
import { useNodeDelay } from '@/stores/telemetryStore'

export const AssetNodeRow = memo(function AssetNodeRow({
  node,
  splitMode,
  canAddRelay,
  placedTier,
  placedSourceKey,
  excluded,
  onAddRelay,
  onCreateExit,
  onToggleExclude,
}: {
  node: NodeRef
  splitMode: boolean
  canAddRelay: boolean
  placedTier: 1 | 2 | null
  placedSourceKey: string | null
  excluded: boolean
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleExclude: (tier: 1 | 2, sourceKey: string, fingerprint: string) => void
}) {
  const delay = useNodeDelay(node.sourceId, node.fingerprint)

  return (
    <div
      draggable
      onDragStart={(e) => startAssetDrag(e, { kind: 'node', node })}
      className={cn(
        'flex cursor-grab items-center justify-between gap-1.5 rounded-md border bg-card px-2 py-1.5 text-xs active:cursor-grabbing',
        excluded ? 'border-border/50 opacity-60' : 'border-border',
      )}
    >
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <Server className="h-3 w-3 shrink-0 text-muted-foreground" />
          <span
            className={cn(
              'truncate font-medium text-foreground',
              excluded && 'line-through',
            )}
          >
            {node.displayName}
          </span>
          {delay !== undefined && (
            <span
              className={cn(
                'shrink-0 font-mono text-[10px]',
                delay === null
                  ? 'text-destructive'
                  : delay < 150
                    ? 'text-success'
                    : 'text-warning-foreground dark:text-warning',
              )}
            >
              {delay === null ? '超时' : `${delay}ms`}
            </span>
          )}
        </div>
        <p className="truncate pl-4.5 text-[10px] text-muted-foreground">
          {node.entryDomain || node.fingerprint.slice(0, 10)}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-0.5">
        {placedTier !== null && placedSourceKey !== null && (
          <Button
            size="sm"
            variant="ghost"
            title={excluded ? '恢复入中继池' : '从该中继包排除'}
            onClick={() =>
              onToggleExclude(placedTier, placedSourceKey, node.fingerprint)
            }
          >
            {excluded ? (
              <RotateCcw className="h-3 w-3 text-primary" />
            ) : (
              <Ban className="h-3 w-3 text-muted-foreground hover:text-destructive" />
            )}
          </Button>
        )}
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
  )
})

export function GroupCapsuleBlock({
  group,
  memberNodes,
  splitMode,
  canAddRelay,
  selectedExit,
  forceExpanded,
  onAddRelay,
  onCreateExit,
  onToggleExclude,
}: {
  group: GroupCapsuleSummary
  memberNodes: NodeRef[]
  splitMode: boolean
  canAddRelay: boolean
  selectedExit: ChainExit | null
  forceExpanded: boolean
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleExclude: (tier: 1 | 2, sourceKey: string, fingerprint: string) => void
}) {
  const [open, setOpen] = useState(false)
  const expanded = forceExpanded || open
  const groupKey = `group:${group.sourceId}:${group.groupName}`
  const placed = findPlacedCapsule(selectedExit, groupKey)

  return (
    <div className="flex flex-col gap-1 rounded-md border border-primary/25 bg-primary/5 p-1.5 text-xs">
      <div
        draggable
        onDragStart={(e) =>
          startAssetDrag(e, {
            kind: 'group',
            sourceId: group.sourceId,
            groupName: group.groupName,
          })
        }
        className="flex cursor-grab items-center justify-between gap-1 active:cursor-grabbing"
      >
        <button
          type="button"
          onClick={() => setOpen((prev) => !prev)}
          className="flex min-w-0 flex-1 items-center gap-1 text-left"
        >
          {expanded ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
          )}
          <FolderTree className="h-3.5 w-3.5 shrink-0 text-primary" />
          <span className="truncate font-medium text-foreground">
            {group.groupName}
          </span>
          <Badge variant="outline">{memberNodes.length}</Badge>
          {placed && <Badge variant="success">已入池</Badge>}
        </button>

        <div className="flex shrink-0 items-center gap-0.5">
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

      {expanded && memberNodes.length > 0 && (
        <div className="flex flex-col gap-1 pl-2">
          {memberNodes.map((node) => (
            <AssetNodeRow
              key={`${groupKey}:${node.fingerprint}`}
              node={node}
              splitMode={splitMode}
              canAddRelay={canAddRelay}
              placedTier={placed?.tier ?? null}
              placedSourceKey={placed ? groupKey : null}
              excluded={
                placed ? isNodeExcludedByPatterns(node, placed.exclude) : false
              }
              onAddRelay={onAddRelay}
              onCreateExit={onCreateExit}
              onToggleExclude={onToggleExclude}
            />
          ))}
        </div>
      )}
    </div>
  )
}
