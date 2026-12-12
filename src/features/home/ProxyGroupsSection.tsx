import { Layers } from 'lucide-react'

import type { CustomProxyGroup, OutboundTarget } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'

interface ProxyGroupsSectionProps {
  customGroups: CustomProxyGroup[]
  currentTarget: OutboundTarget
  onSelect: (target: OutboundTarget) => void
}

export function ProxyGroupsSection({
  customGroups,
  currentTarget,
  onSelect,
}: ProxyGroupsSectionProps) {
  const t = useT()

  if (customGroups.length === 0) {
    return null
  }

  return (
    <section className="flex flex-col gap-3">
      <div className="flex items-center gap-2">
        <Layers className="h-4 w-4 text-muted-foreground" />
        <h2 className="text-sm font-semibold text-foreground">
          {t.homeCustomGroupsTitle}
        </h2>
      </div>
      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
        {customGroups.map((group) => {
          const selected =
            currentTarget.kind === 'customGroup' &&
            currentTarget.group_id === group.id
          return (
            <button
              key={group.id}
              type="button"
              onClick={() =>
                onSelect({ kind: 'customGroup', group_id: group.id })
              }
              className={cn(
                'flex items-center justify-between rounded-lg border bg-card px-3.5 py-2.5 text-left text-xs transition-colors',
                selected
                  ? 'border-primary ring-1 ring-primary'
                  : 'border-border hover:border-primary/50',
              )}
            >
              <span className="truncate font-medium text-foreground">
                {group.name}
              </span>
              <Badge variant="secondary">{t.homeCustomGroupBadge}</Badge>
            </button>
          )
        })}
      </div>
    </section>
  )
}
