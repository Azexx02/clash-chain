import {
  ChevronDown,
  ChevronRight,
  FolderTree,
  Lock,
  Plus,
  RotateCcw,
  Server,
  Trash2,
} from 'lucide-react'
import { memo, useState } from 'react'

import type {
  GroupCapsuleSummary,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { startAssetDrag } from '@/features/chain-workbench/dnd'
import { countPlacedBasePackage } from '@/features/chain-workbench/swimlaneItems'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useNodeDelay } from '@/stores/telemetryStore'

export const AssetNodeRow = memo(function AssetNodeRow({
  node,
  splitMode,
  globallyRemoved,
  onAddRelay,
  onCreateExit,
  onToggleGlobalExclude,
}: {
  node: NodeRef
  splitMode: boolean
  globallyRemoved: boolean
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleGlobalExclude: (
    sourceId: string,
    fingerprint: string,
  ) => Promise<boolean>
}) {
  const t = useT()
  const delay = useNodeDelay(node.sourceId, node.fingerprint)

  return (
    <div
      draggable={!globallyRemoved}
      onDragStart={(e) => startAssetDrag(e, { kind: 'node', node })}
      className={cn(
        'flex items-center justify-between gap-1.5 rounded-md border bg-card px-2 py-1.5 text-xs',
        !globallyRemoved && 'cursor-grab active:cursor-grabbing',
        globallyRemoved ? 'border-border/50 opacity-60' : 'border-border',
      )}
    >
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <Server className="h-3 w-3 shrink-0 text-muted-foreground" />
          <span
            className={cn(
              'truncate font-medium text-foreground',
              globallyRemoved && 'line-through',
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
              {delay === null ? t.delayTimeout : `${delay}ms`}
            </span>
          )}
        </div>
        <p className="truncate pl-4.5 text-[10px] text-muted-foreground">
          {node.entryDomain || node.fingerprint.slice(0, 10)}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-0.5">
        <Button
          size="sm"
          variant="ghost"
          title={
            globallyRemoved ? t.assetRestoreToPoolTip : t.assetRemoveFromPoolTip
          }
          onClick={() => {
            void onToggleGlobalExclude(node.sourceId, node.fingerprint)
          }}
        >
          {globallyRemoved ? (
            <RotateCcw className="h-3 w-3 text-primary" />
          ) : (
            <Trash2 className="h-3 w-3 text-muted-foreground hover:text-destructive" />
          )}
        </Button>

        {!globallyRemoved && (
          <>
            <Button
              size="sm"
              variant="ghost"
              title={t.assetAddRelayTip}
              onClick={() => onAddRelay(1, { kind: 'node', node })}
            >
              <Plus className="h-3 w-3" />
              <span>{splitMode ? t.assetTier1Short : t.assetRelayShort}</span>
            </Button>
            {splitMode && (
              <Button
                size="sm"
                variant="ghost"
                title={t.assetAddTier2Tip}
                onClick={() => onAddRelay(2, { kind: 'node', node })}
              >
                <span>{t.assetTier2Short}</span>
              </Button>
            )}
            <Button
              size="sm"
              variant="outline"
              title={t.assetCreateExitTip}
              onClick={() => onCreateExit(node)}
            >
              <Lock className="h-3 w-3" />
            </Button>
          </>
        )}
      </div>
    </div>
  )
})

export function GroupCapsuleBlock({
  group,
  memberNodes,
  splitMode,
  relayPool,
  forceExpanded,
  onAddRelay,
  onCreateExit,
  onToggleGlobalExclude,
}: {
  group: GroupCapsuleSummary
  memberNodes: NodeRef[]
  splitMode: boolean
  relayPool: RelayPoolConfig
  forceExpanded: boolean
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleGlobalExclude: (
    sourceId: string,
    fingerprint: string,
  ) => Promise<boolean>
}) {
  const t = useT()
  const [open, setOpen] = useState(false)
  const expanded = forceExpanded || open
  const groupKey = `group:${group.sourceId}:${group.groupName}`
  const placed = countPlacedBasePackage(
    relayPool,
    group.sourceId,
    group.groupName,
  )
  const limit = splitMode ? 1 : Math.max(1, relayPool.maxHops || 2)
  const canAddTier1 = splitMode ? placed.tier1 < 1 : placed.total < limit
  const canAddTier2 = splitMode && placed.tier2 < 1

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
          {placed.total > 0 && (
            <Badge variant="success">
              {placed.total > 1
                ? `${t.assetPlacedCountPrefix}${placed.total}`
                : t.assetPlacedBadge}
            </Badge>
          )}
        </button>

        <div className="flex shrink-0 items-center gap-0.5">
          <Button
            size="sm"
            variant="ghost"
            disabled={!canAddTier1}
            onClick={() =>
              onAddRelay(1, {
                kind: 'group',
                source_id: group.sourceId,
                group_name: group.groupName,
                exclude: [],
                instance_id: null,
              })
            }
          >
            {splitMode ? t.assetAddTier1Btn : t.assetAddRelayBtn}
          </Button>
          {splitMode && (
            <Button
              size="sm"
              variant="ghost"
              disabled={!canAddTier2}
              onClick={() =>
                onAddRelay(2, {
                  kind: 'group',
                  source_id: group.sourceId,
                  group_name: group.groupName,
                  exclude: [],
                  instance_id: null,
                })
              }
            >
              {t.assetAddTier2Btn}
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
              globallyRemoved={false}
              onAddRelay={onAddRelay}
              onCreateExit={onCreateExit}
              onToggleGlobalExclude={onToggleGlobalExclude}
            />
          ))}
        </div>
      )}
    </div>
  )
}
