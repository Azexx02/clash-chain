import { Gauge, RefreshCw, Shield } from 'lucide-react'
import { memo } from 'react'

import type { NodeRef } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { cn } from '@/lib/utils'
import { type MessageMap, useT } from '@/locales/messages'
import {
  useNodeDelay,
  useNodeTesting,
  useTelemetryStore,
} from '@/stores/telemetryStore'

interface RegularNodeTileProps {
  label: string
  node: NodeRef
  selected: boolean
  onSelect: () => void
}

function delayBadgeMeta(
  delay: number | null | undefined,
  testing: boolean,
  t: MessageMap,
): {
  text: string
  variant: 'outline' | 'success' | 'warning' | 'destructive'
} {
  if (testing) {
    return { text: t.delayTesting, variant: 'outline' }
  }
  if (delay === undefined) {
    return { text: '--', variant: 'outline' }
  }
  if (delay === null) {
    return { text: t.delayTimeout, variant: 'destructive' }
  }
  if (delay < 150) {
    return { text: `${delay}ms`, variant: 'success' }
  }
  if (delay < 350) {
    return { text: `${delay}ms`, variant: 'warning' }
  }
  return { text: `${delay}ms`, variant: 'destructive' }
}

export const RegularNodeTile = memo(function RegularNodeTile({
  label,
  node,
  selected,
  onSelect,
}: RegularNodeTileProps) {
  const t = useT()
  const delay = useNodeDelay(node.sourceId, node.fingerprint)
  const testing = useNodeTesting(node.sourceId, node.fingerprint)
  const probeNodes = useTelemetryStore((s) => s.probeNodes)
  const badge = delayBadgeMeta(delay, testing, t)

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          onSelect()
        }
      }}
      className={cn(
        'flex cursor-pointer items-center justify-between gap-2 rounded-lg border bg-card px-3.5 py-2.5 text-left text-xs transition-colors',
        selected
          ? 'border-primary ring-1 ring-primary'
          : 'border-border hover:border-primary/50',
      )}
    >
      <div className="min-w-0 flex-1">
        <span className="block truncate font-medium text-foreground">
          {node.displayName}
        </span>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <Badge variant={badge.variant} className="font-mono">
          {badge.text}
        </Badge>
        <button
          type="button"
          disabled={testing}
          title={t.testNodeDelayTip}
          onClick={(e) => {
            e.stopPropagation()
            void probeNodes([node])
          }}
          className="rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-50"
        >
          {testing ? (
            <RefreshCw className="h-3 w-3 animate-spin" />
          ) : (
            <Gauge className="h-3 w-3" />
          )}
        </button>
        <Badge variant="outline">
          <Shield className="h-3 w-3" />
          <span>{label}</span>
        </Badge>
      </div>
    </div>
  )
})
