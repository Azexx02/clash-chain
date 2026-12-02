import {
  ChevronDown,
  ChevronRight,
  Gauge,
  Package,
  RefreshCw,
} from 'lucide-react'
import { useMemo, useState } from 'react'

import type {
  GroupCapsuleSummary,
  NodeRef,
  RelayPoolConfig,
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
import { countPlacedBasePackage } from '@/features/chain-workbench/swimlaneItems'
import { useT } from '@/locales/messages'
import { useTelemetryStore } from '@/stores/telemetryStore'

interface SubscriptionAssetBlockProps {
  sub: SubscriptionSummary
  query: string
  defaultExpanded: boolean
  relayPool: RelayPoolConfig
  subExcludedSet: Set<string>
  workbenchExcludedSet: Set<string>
  onAddRelay: (tier: 1 | 2, item: RelaySourceItem) => void
  onCreateExit: (node: NodeRef) => void
  onToggleGlobalExclude: (
    sourceId: string,
    fingerprint: string,
  ) => Promise<boolean>
}

export function SubscriptionAssetBlock({
  sub,
  query,
  defaultExpanded,
  relayPool,
  subExcludedSet,
  workbenchExcludedSet,
  onAddRelay,
  onCreateExit,
  onToggleGlobalExclude,
}: SubscriptionAssetBlockProps) {
  const t = useT()
  const [expanded, setExpanded] = useState(defaultExpanded)
  const [showMetaGroups, setShowMetaGroups] = useState(false)
  const [showRemovedNodes, setShowRemovedNodes] = useState(false)
  const probeNodes = useTelemetryStore((s) => s.probeNodes)
  const batchTesting = useTelemetryStore((s) => s.batchTesting)

  const lower = query.trim().toLowerCase()
  const isExpanded = lower !== '' || expanded
  const splitMode = relayPool.tierMode === 'split2_tier'
  const placedSub = countPlacedBasePackage(relayPool, sub.sourceId)
  const maxCopies = splitMode ? 1 : Math.max(1, relayPool.maxHops || 2)
  const canAddSub = splitMode
    ? placedSub.tier1 < 1
    : placedSub.total < maxCopies

  const nodeByFp = useMemo(
    () => new Map(sub.nodes.map((n) => [n.fingerprint, n])),
    [sub.nodes],
  )

  const isHiddenAnywhere = (n: NodeRef) => {
    const tok = `${n.sourceId}:${n.fingerprint}`
    return subExcludedSet.has(tok) || workbenchExcludedSet.has(tok)
  }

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

  const { activeNodes, removedNodes } = useMemo(() => {
    const active: NodeRef[] = []
    const removed: NodeRef[] = []
    for (const n of sub.nodes) {
      const tok = `${n.sourceId}:${n.fingerprint}`
      if (subExcludedSet.has(tok)) continue
      const matches =
        lower === '' ||
        n.displayName.toLowerCase().includes(lower) ||
        n.entryDomain.toLowerCase().includes(lower)
      if (!matches) continue
      if (workbenchExcludedSet.has(tok)) removed.push(n)
      else active.push(n)
    }
    return { activeNodes: active, removedNodes: removed }
  }, [sub.nodes, subExcludedSet, workbenchExcludedSet, lower])

  const resolveMembers = (g: GroupCapsuleSummary): NodeRef[] =>
    g.memberFingerprints
      .map((fp) => nodeByFp.get(fp))
      .filter((n): n is NodeRef => n !== undefined && !isHiddenAnywhere(n))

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
          <Badge variant="outline">{activeNodes.length}</Badge>
          {placedSub.total > 0 && (
            <Badge variant="success">
              {placedSub.total > 1
                ? `${t.assetPlacedCountPrefix}${placedSub.total}`
                : t.assetPlacedBadge}
            </Badge>
          )}
        </button>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            size="sm"
            variant="ghost"
            disabled={batchTesting || activeNodes.length === 0}
            title={t.assetProbeSubTip}
            onClick={() => {
              void probeNodes(activeNodes)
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
            disabled={!canAddSub}
            onClick={() =>
              onAddRelay(1, {
                kind: 'subscription',
                source_id: sub.sourceId,
                label: sub.label,
                exclude: [],
                instance_id: null,
              })
            }
          >
            {t.assetAddPkgBtn}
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
              relayPool={relayPool}
              forceExpanded={lower !== ''}
              onAddRelay={onAddRelay}
              onCreateExit={onCreateExit}
              onToggleGlobalExclude={onToggleGlobalExclude}
            />
          ))}

          {metaGroups.length > 0 && (
            <button
              type="button"
              onClick={() => setShowMetaGroups((prev) => !prev)}
              className="self-start text-[11px] text-muted-foreground underline hover:text-foreground"
            >
              {showMetaGroups
                ? t.assetHideMetaGroups
                : `${t.assetShowMetaPrefix}${metaGroups.length}${t.assetShowMetaSuffix}`}
            </button>
          )}

          {showMetaGroups &&
            metaGroups.map((group) => (
              <GroupCapsuleBlock
                key={`${group.sourceId}:${group.groupName}`}
                group={group}
                memberNodes={resolveMembers(group)}
                splitMode={splitMode}
                relayPool={relayPool}
                forceExpanded={false}
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
                onToggleGlobalExclude={onToggleGlobalExclude}
              />
            ))}

          <div className="flex flex-col gap-1">
            {activeNodes.map((node) => (
              <AssetNodeRow
                key={`${node.sourceId}:${node.fingerprint}`}
                node={node}
                splitMode={splitMode}
                globallyRemoved={false}
                onAddRelay={onAddRelay}
                onCreateExit={onCreateExit}
                onToggleGlobalExclude={onToggleGlobalExclude}
              />
            ))}
          </div>

          {removedNodes.length > 0 && (
            <div className="flex flex-col gap-1 pt-1">
              <button
                type="button"
                onClick={() => setShowRemovedNodes((prev) => !prev)}
                className="self-start text-[11px] text-muted-foreground underline hover:text-foreground"
              >
                {showRemovedNodes
                  ? t.assetHideRemoved
                  : `${t.assetShowRemovedPrefix}${removedNodes.length}${t.assetShowRemovedSuffix}`}
              </button>
              {showRemovedNodes &&
                removedNodes.map((node) => (
                  <AssetNodeRow
                    key={`removed:${node.sourceId}:${node.fingerprint}`}
                    node={node}
                    splitMode={splitMode}
                    globallyRemoved
                    onAddRelay={onAddRelay}
                    onCreateExit={onCreateExit}
                    onToggleGlobalExclude={onToggleGlobalExclude}
                  />
                ))}
            </div>
          )}
        </div>
      )}
    </div>
  )
}
