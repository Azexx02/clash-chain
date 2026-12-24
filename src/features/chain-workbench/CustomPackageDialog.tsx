import { Check, ListChecks, ListX, Search } from 'lucide-react'
import { useMemo, useState } from 'react'

import type { NodeRef, SubscriptionSummary } from '@/api/chain'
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
import { ScrollArea } from '@/components/ui/scroll-area'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'

export interface EditingCustomPackage {
  tier: 1 | 2
  sourceKey: string
  packageId: string
  label: string
  nodes: NodeRef[]
}

export interface CustomPackageDialogProps {
  open: boolean
  splitMode: boolean
  initialTier: 1 | 2
  editing: EditingCustomPackage | null
  subscriptions: SubscriptionSummary[]
  excludedTokens: ReadonlySet<string>
  onClose: () => void
  onSave: (payload: {
    tier: 1 | 2
    sourceKey?: string
    label: string
    nodes: NodeRef[]
  }) => void
}

function nodeKey(node: NodeRef): string {
  return `${node.sourceId}:${node.fingerprint}`
}

interface CustomPackageFormProps {
  splitMode: boolean
  initialTier: 1 | 2
  editing: EditingCustomPackage | null
  subscriptions: SubscriptionSummary[]
  excludedTokens: ReadonlySet<string>
  onClose: () => void
  onSave: CustomPackageDialogProps['onSave']
}

function CustomPackageForm({
  splitMode,
  initialTier,
  editing,
  subscriptions,
  excludedTokens,
  onClose,
  onSave,
}: CustomPackageFormProps) {
  const t = useT()
  const [label, setLabel] = useState(editing?.label ?? '')
  const [tier, setTier] = useState<1 | 2>(editing?.tier ?? initialTier)
  const [query, setQuery] = useState('')
  const [selected, setSelected] = useState<Map<string, NodeRef>>(() => {
    const valid = new Map<string, NodeRef>()
    for (const sub of subscriptions) {
      for (const node of sub.nodes) {
        const key = nodeKey(node)
        if (!excludedTokens.has(key)) valid.set(key, node)
      }
    }
    const map = new Map<string, NodeRef>()
    for (const node of editing?.nodes ?? []) {
      const key = nodeKey(node)
      const fresh = valid.get(key)
      if (fresh) map.set(key, fresh)
    }
    return map
  })

  const groupedSubs = useMemo(() => {
    const q = query.trim().toLowerCase()
    return subscriptions
      .map((sub) => {
        const nodes = sub.nodes.filter((n) => {
          if (excludedTokens.has(nodeKey(n))) return false
          if (!q) return true
          return (
            n.displayName.toLowerCase().includes(q) ||
            n.entryDomain.toLowerCase().includes(q)
          )
        })
        return { sourceId: sub.sourceId, label: sub.label, nodes }
      })
      .filter((group) => group.nodes.length > 0)
  }, [excludedTokens, query, subscriptions])

  const toggleNode = (node: NodeRef) => {
    const key = nodeKey(node)
    setSelected((prev) => {
      const next = new Map(prev)
      if (next.has(key)) next.delete(key)
      else next.set(key, node)
      return next
    })
  }

  const selectGroupNodes = (nodes: NodeRef[]) => {
    setSelected((prev) => {
      const next = new Map(prev)
      for (const node of nodes) next.set(nodeKey(node), node)
      return next
    })
  }

  const deselectGroupNodes = (nodes: NodeRef[]) => {
    setSelected((prev) => {
      const next = new Map(prev)
      for (const node of nodes) next.delete(nodeKey(node))
      return next
    })
  }

  const canSave = label.trim().length > 0 && selected.size > 0

  return (
    <DialogContent className="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>
          {editing ? t.customPkgEditTitle : t.customPkgNewTitle}
        </DialogTitle>
        <DialogDescription>{t.customPkgDesc}</DialogDescription>
      </DialogHeader>

      <div className="space-y-3 py-1">
        <div className="space-y-1.5">
          <label className="text-xs font-medium text-foreground">
            {t.customPkgNameLabel}
          </label>
          <Input
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            placeholder={t.customPkgNamePlaceholder}
            autoFocus
          />
        </div>

        {!editing && splitMode ? (
          <div className="space-y-1.5">
            <label className="text-xs font-medium text-foreground">
              {t.customPkgTierLabel}
            </label>
            <div className="flex gap-2">
              <Button
                type="button"
                size="sm"
                variant={tier === 1 ? 'default' : 'outline'}
                onClick={() => setTier(1)}
              >
                {t.zoneRelay1}
              </Button>
              <Button
                type="button"
                size="sm"
                variant={tier === 2 ? 'default' : 'outline'}
                onClick={() => setTier(2)}
              >
                {t.zoneRelay2}
              </Button>
            </div>
          </div>
        ) : null}

        <div className="space-y-1.5">
          <div className="flex items-center justify-between">
            <label className="text-xs font-medium text-foreground">
              {t.customPkgMembersLabel}
            </label>
            <Badge variant="secondary">{selected.size}</Badge>
          </div>
          <div className="relative">
            <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted-foreground" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.customPkgSearchPlaceholder}
              className="pl-8 text-xs"
            />
          </div>
          <ScrollArea className="h-56 rounded-md border border-border p-2">
            {groupedSubs.length === 0 ? (
              <p className="py-6 text-center text-xs text-muted-foreground">
                {t.customPkgEmptyNodes}
              </p>
            ) : (
              <div className="space-y-3">
                {groupedSubs.map((group) => {
                  const groupSelectedCount = group.nodes.filter((n) =>
                    selected.has(nodeKey(n)),
                  ).length
                  return (
                    <div key={group.sourceId} className="space-y-1">
                      <div className="flex items-center justify-between gap-2 px-1">
                        <p className="truncate text-[11px] font-medium text-muted-foreground">
                          {group.label} ({groupSelectedCount}/
                          {group.nodes.length})
                        </p>
                        <div className="flex shrink-0 items-center gap-1">
                          <Button
                            type="button"
                            size="icon"
                            variant="ghost"
                            className="h-6 w-6"
                            title={t.customGroupSelectAll}
                            aria-label={t.customGroupSelectAll}
                            disabled={groupSelectedCount === group.nodes.length}
                            onClick={() => selectGroupNodes(group.nodes)}
                          >
                            <ListChecks className="h-3.5 w-3.5" />
                          </Button>
                          <Button
                            type="button"
                            size="icon"
                            variant="ghost"
                            className="h-6 w-6"
                            title={t.customGroupDeselectAll}
                            aria-label={t.customGroupDeselectAll}
                            disabled={groupSelectedCount === 0}
                            onClick={() => deselectGroupNodes(group.nodes)}
                          >
                            <ListX className="h-3.5 w-3.5" />
                          </Button>
                        </div>
                      </div>
                      <div className="space-y-1">
                        {group.nodes.map((node) => {
                          const key = nodeKey(node)
                          const checked = selected.has(key)
                          return (
                            <button
                              key={key}
                              type="button"
                              onClick={() => toggleNode(node)}
                              className={cn(
                                'flex w-full items-center justify-between gap-2 rounded-md border px-2.5 py-1.5 text-left text-xs transition-colors',
                                checked
                                  ? 'border-primary/60 bg-primary/10 text-foreground'
                                  : 'border-transparent hover:bg-muted/60 text-foreground',
                              )}
                            >
                              <div className="min-w-0 flex-1">
                                <div className="truncate font-medium">
                                  {node.displayName}
                                </div>
                                <div className="truncate text-[10px] text-muted-foreground">
                                  {node.entryDomain}
                                </div>
                              </div>
                              <span
                                className={cn(
                                  'flex h-4 w-4 shrink-0 items-center justify-center rounded border',
                                  checked
                                    ? 'border-primary bg-primary text-primary-foreground'
                                    : 'border-border bg-background',
                                )}
                              >
                                {checked ? <Check className="h-3 w-3" /> : null}
                              </span>
                            </button>
                          )
                        })}
                      </div>
                    </div>
                  )
                })}
              </div>
            )}
          </ScrollArea>
        </div>
      </div>

      <div className="flex justify-end gap-2 pt-2">
        <Button type="button" variant="outline" onClick={onClose}>
          {t.cancelBtn}
        </Button>
        <Button
          type="button"
          disabled={!canSave}
          onClick={() => {
            onSave({
              tier,
              sourceKey: editing?.sourceKey,
              label: label.trim(),
              nodes: Array.from(selected.values()),
            })
            onClose()
          }}
        >
          {t.customPkgSaveBtn}
        </Button>
      </div>
    </DialogContent>
  )
}

export function CustomPackageDialog({
  open,
  onClose,
  ...rest
}: CustomPackageDialogProps) {
  const formKey = rest.editing ? rest.editing.sourceKey : 'new'
  return (
    <Dialog
      open={open}
      onOpenChange={(nextOpen) => {
        if (!nextOpen) onClose()
      }}
    >
      {open ? (
        <CustomPackageForm key={formKey} {...rest} onClose={onClose} />
      ) : null}
    </Dialog>
  )
}
