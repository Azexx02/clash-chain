import { AlertTriangle, Package, SlidersHorizontal } from 'lucide-react'

import type { SubscriptionSummary } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { useT } from '@/locales/messages'

interface ParsedSubscriptionCardProps {
  sub: SubscriptionSummary
  excludedSet: Set<string>
  onManageNodes: (sourceId: string) => void
}

export function ParsedSubscriptionCard({
  sub,
  excludedSet,
  onManageNodes,
}: ParsedSubscriptionCardProps) {
  const t = useT()
  const removedCount = sub.nodes.filter((n) =>
    excludedSet.has(`${n.sourceId}:${n.fingerprint}`),
  ).length
  const activeCount = sub.nodes.length - removedCount

  return (
    <div className="rounded-lg border border-border bg-muted/30 p-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 font-medium text-foreground">
          <Package className="h-3.5 w-3.5 text-primary" />
          <span>{sub.label}</span>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <Badge variant="secondary">
            {activeCount}/{sub.nodes.length}
            {t.nodesCountSuffix}
          </Badge>
          {removedCount > 0 && (
            <Badge variant="outline">
              {t.subNodesRemovedLabel}
              {removedCount}
            </Badge>
          )}
          <Badge variant="outline">
            {sub.groups.length}
            {t.groupsCountSuffix}
          </Badge>
          <Button
            size="sm"
            variant="outline"
            disabled={sub.nodes.length === 0}
            onClick={() => onManageNodes(sub.sourceId)}
          >
            <SlidersHorizontal className="h-3 w-3" />
            <span>{t.subNodesManageBtn}</span>
          </Button>
        </div>
      </div>
      {sub.warnings.length > 0 && (
        <div className="mt-2 flex flex-col gap-1 text-[11px] text-warning-foreground dark:text-warning">
          {sub.warnings.map((warn) => (
            <div key={warn} className="flex items-center gap-1">
              <AlertTriangle className="h-3 w-3 shrink-0" />
              <span>{warn}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
