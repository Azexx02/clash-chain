import { ListChecks, ListX } from 'lucide-react'

import type { NodeRef } from '@/api/chain'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'
import { useT } from '@/locales/messages'

interface NodeOption {
  subLabel: string
  token: string
  node: NodeRef
}

interface ProxyGroupNodePickerProps {
  query: string
  onQueryChange: (query: string) => void
  availableNodes: NodeOption[]
  memberTokens: ReadonlySet<string>
  onToggleMember: (token: string) => void
  onSelectAllVisible: () => void
  onDeselectAllVisible: () => void
}

export function ProxyGroupNodePicker({
  query,
  onQueryChange,
  availableNodes,
  memberTokens,
  onToggleMember,
  onSelectAllVisible,
  onDeselectAllVisible,
}: ProxyGroupNodePickerProps) {
  const t = useT()
  const selectedVisibleCount = availableNodes.filter((item) =>
    memberTokens.has(item.token),
  ).length

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-medium text-foreground">
          {t.customGroupNodesLabel} ({memberTokens.size})
        </span>
        <div className="flex items-center gap-1.5">
          <Button
            type="button"
            size="icon"
            variant="outline"
            className="h-7 w-7"
            title={t.customGroupSelectAll}
            aria-label={t.customGroupSelectAll}
            disabled={
              availableNodes.length === 0 ||
              selectedVisibleCount === availableNodes.length
            }
            onClick={onSelectAllVisible}
          >
            <ListChecks className="h-3.5 w-3.5" />
          </Button>
          <Button
            type="button"
            size="icon"
            variant="outline"
            className="h-7 w-7"
            title={t.customGroupDeselectAll}
            aria-label={t.customGroupDeselectAll}
            disabled={selectedVisibleCount === 0}
            onClick={onDeselectAllVisible}
          >
            <ListX className="h-3.5 w-3.5" />
          </Button>
          <Input
            value={query}
            onChange={(e) => onQueryChange(e.target.value)}
            placeholder={t.subNodesSearchPlaceholder}
            className="h-7 w-40 text-xs"
          />
        </div>
      </div>
      <ScrollArea className="h-44 rounded-md border border-border bg-muted/20 p-2">
        <div className="flex flex-col gap-1">
          {availableNodes.map(({ subLabel, token, node }) => {
            const checked = memberTokens.has(token)
            return (
              <label
                key={token}
                className="flex cursor-pointer items-center justify-between gap-2 rounded px-2 py-1 hover:bg-muted/60"
              >
                <span className="flex min-w-0 items-center gap-2">
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => onToggleMember(token)}
                    className="h-3.5 w-3.5 accent-primary"
                  />
                  <span className="truncate font-medium text-foreground">
                    {node.displayName}
                  </span>
                </span>
                <span className="shrink-0 text-[11px] text-muted-foreground">
                  {subLabel}
                </span>
              </label>
            )
          })}
        </div>
      </ScrollArea>
    </div>
  )
}
