import {
  ChevronDown,
  ChevronRight,
  Gauge,
  Package,
  RefreshCw,
} from 'lucide-react'
import { useMemo, useState } from 'react'

import type {
  ChainExit,
  GroupCapsuleSummary,
  NodeRef,
  RelaySourceItem,
  SubscriptionSummary,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  AssetNodeRow,
  GroupCapsuleBlock,
} from '@/features/chain-workbench/AssetGroupBlock'
import { startAssetDrag } from '@/features/chain-workbench/dnd'
import { isNodeExcludedByPatterns } from '@/features/chain-workbench/layout'
import { findPlacedCapsule } from '@/features/chain-workbench/swimlaneItems'
import { useTelemetryStore } from '@/stores/telemetryStore'

interface SubscriptionAssetBlockProps {
  sub: SubscriptionSummary
  query: string
  defaultExpanded: boolean
  selectedExit: ChainExit | null
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleExclude: (tier: 1 | 2, sourceKey: string, fingerprint: string) => void
}

export function SubscriptionAssetBlock({
  sub,
  query,
  defaultExpanded,
  selectedExit,
  onAddRelay,
  onCreateExit,
  onToggleExclude,
}: SubscriptionAssetBlockProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const [showMetaGroups, setShowMetaGroups] = useState(false)
  const probeNodes = useTelemetryStore((s) => s.probeNodes)
  const batchTesting = useTelemetryStore((s) => s.batchTesting)

  const lower = query.trim().toLowerCase()
  const isExpanded = lower !== '' || expanded
  const splitMode = selectedExit?.relayPool.tierMode === 'split2_tier'
  const canAddRelay = selectedExit !== null
  const subKey = `sub:${sub.sourceId}`
  const placedSub = findPlacedCapsule(selectedExit, subKey)

  const nodeByFp = useMemo(
    () => new Map(sub.nodes.map((n) => [n.fingerprint, n])),
    [sub.nodes],
  )

  const { subsetGroups, metaGroups } = useMemo(() => {
    const subsets: GroupCapsuleSummary[] = []
    const metas: GroupCapsuleSummary[] = []
    const seenSig = new Set<string>()
    for (const g of sub.groups) {
      if (lower !== '' && !g.groupName.toLowerCase().includes(lower)) {
        continue
      }
      if (g.memberFingerprints.length >= sub.nodes.length) {
        metas.push(g)
        continue
      }
      const sig = [...g.memberFingerprints].sort().join(',')
      if (seenSig.has(sig)) {
        continue
      }
      seenSig.add(sig)
      subsets.push(g)
    }
    return { subsetGroups: subsets, metaGroups: metas }
  }, [sub.groups, sub.nodes.length, lower])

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

  const resolveMembers = (g: GroupCapsuleSummary): NodeRef[] =>
    g.memberFingerprints
      .map((fp) => nodeByFp.get(fp))
      .filter((n): n is NodeRef => n !== undefined)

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
        className="flex cursor-grab items-center justify-between gap-1.5 active:cursor-grabbing"
      >
        <button
          type="button"
          onClick={() => setExpanded((prev) => !prev)}
          className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
        >
          {isExpanded ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
          )}
          <Package className="h-3.5 w-3.5 shrink-0 text-primary" />
          <span className="truncate text-xs font-semibold text-foreground">
            {sub.label}
          </span>
          <Badge variant="outline">{sub.nodes.length}</Badge>
          {placedSub && <Badge variant="success">已入池</Badge>}
        </button>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            size="sm"
            variant="ghost"
            disabled={batchTesting || sub.nodes.length === 0}
            title="测速此订阅全部节点"
            onClick={() => {
              void probeNodes(sub.nodes)
            }}
          >
            {batchTesting ? (
              <RefreshCw className="h-3 w-3 animate-spin" />
            ) : (
              <Gauge className="h-3 w-3" />
            )}
          </Button>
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
            +整包
          </Button>
        </div>
      </div>

      {isExpanded && (
        <div className="flex flex-col gap-1.5">
          {subsetGroups.map((group) => (
            <GroupCapsuleBlock
              key={`${group.sourceId}:${group.groupName}`}
              group={group}
              memberNodes={resolveMembers(group)}
              splitMode={splitMode}
              canAddRelay={canAddRelay}
              selectedExit={selectedExit}
              forceExpanded={lower !== ''}
              onAddRelay={onAddRelay}
              onCreateExit={onCreateExit}
              onToggleExclude={onToggleExclude}
            />
          ))}

          {metaGroups.length > 0 && (
            <button
              type="button"
              onClick={() => setShowMetaGroups((prev) => !prev)}
              className="self-start text-[11px] text-muted-foreground underline hover:text-foreground"
            >
              {showMetaGroups
                ? '收起全量自动分组'
                : `显示 ${metaGroups.length} 个全量自动分组`}
            </button>
          )}

          {showMetaGroups &&
            metaGroups.map((group) => (
              <GroupCapsuleBlock
                key={`${group.sourceId}:${group.groupName}`}
                group={group}
                memberNodes={resolveMembers(group)}
                splitMode={splitMode}
                canAddRelay={canAddRelay}
                selectedExit={selectedExit}
                forceExpanded={false}
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
                onToggleExclude={onToggleExclude}
              />
            ))}

          <div className="flex flex-col gap-1">
            {filteredNodes.map((node) => (
              <AssetNodeRow
                key={`${node.sourceId}:${node.fingerprint}`}
                node={node}
                splitMode={splitMode}
                canAddRelay={canAddRelay}
                placedTier={placedSub?.tier ?? null}
                placedSourceKey={placedSub ? subKey : null}
                excluded={
                  placedSub
                    ? isNodeExcludedByPatterns(node, placedSub.exclude)
                    : false
                }
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
                onToggleExclude={onToggleExclude}
              />
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
