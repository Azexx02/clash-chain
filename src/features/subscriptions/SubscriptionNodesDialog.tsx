import { RotateCcw, Search, X } from 'lucide-react'
import { useMemo, useState } from 'react'

import type { SubscriptionSummary } from '@/api/chain'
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
import { useT } from '@/locales/messages'

interface SubscriptionNodesDialogProps {
  subscription: SubscriptionSummary | null
  isPostImport: boolean
  excludedRelayNodes: string[]
  onClose: () => void
  onSaveExcluded: (nextExcluded: string[]) => Promise<boolean>
}

interface DialogBodyProps {
  subscription: SubscriptionSummary
  isPostImport: boolean
  excludedRelayNodes: string[]
  onClose: () => void
  onSaveExcluded: (nextExcluded: string[]) => Promise<boolean>
}

function SubscriptionNodesBody({
  subscription,
  isPostImport,
  excludedRelayNodes,
  onClose,
  onSaveExcluded,
}: DialogBodyProps) {
  const t = useT()
  const [query, setQuery] = useState('')
  const [saving, setSaving] = useState(false)
  const [draftExcluded, setDraftExcluded] = useState<Set<string>>(() => {
    const prefix = `${subscription.sourceId}:`
    return new Set(excludedRelayNodes.filter((tok) => tok.startsWith(prefix)))
  })

  const filteredNodes = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return subscription.nodes
    return subscription.nodes.filter(
      (n) =>
        n.displayName.toLowerCase().includes(q) ||
        n.entryDomain.toLowerCase().includes(q),
    )
  }, [query, subscription.nodes])

  const removedCount = useMemo(
    () =>
      subscription.nodes.filter((n) =>
        draftExcluded.has(`${n.sourceId}:${n.fingerprint}`),
      ).length,
    [draftExcluded, subscription.nodes],
  )
  const activeCount = subscription.nodes.length - removedCount

  const toggleToken = (token: string) => {
    setDraftExcluded((prev) => {
      const next = new Set(prev)
      if (next.has(token)) next.delete(token)
      else next.add(token)
      return next
    })
  }

  const removeAllVisible = () => {
    setDraftExcluded((prev) => {
      const next = new Set(prev)
      for (const n of filteredNodes) {
        next.add(`${n.sourceId}:${n.fingerprint}`)
      }
      return next
    })
  }

  const restoreAllInSub = () => {
    setDraftExcluded(new Set())
  }

  const handleSave = async () => {
    const prefix = `${subscription.sourceId}:`
    const preservedOther = excludedRelayNodes.filter(
      (tok) => !tok.startsWith(prefix),
    )
    const nextExcluded = [...preservedOther, ...draftExcluded]
    setSaving(true)
    try {
      const ok = await onSaveExcluded(nextExcluded)
      if (ok) onClose()
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="relative min-w-44 flex-1">
          <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted-foreground" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.subNodesSearchPlaceholder}
            className="h-8 pl-8 text-xs"
          />
        </div>
        <div className="flex items-center gap-1.5">
          <Button
            size="sm"
            variant="outline"
            disabled={filteredNodes.length === 0}
            onClick={removeAllVisible}
          >
            <X className="h-3 w-3" />
            <span>{t.subNodesRemoveAllVisible}</span>
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={draftExcluded.size === 0}
            onClick={restoreAllInSub}
          >
            <RotateCcw className="h-3 w-3" />
            <span>{t.subNodesRestoreAllVisible}</span>
          </Button>
        </div>
      </div>

      <div className="flex items-center justify-between text-[11px] text-muted-foreground">
        <span>
          {subscription.label} · {t.subNodesActiveLabel}
          {activeCount}
          {t.subNodesRemovedLabel}
          {removedCount}
          {t.subNodesCountUnit}
        </span>
        {isPostImport && (
          <span>
            {subscription.nodes.length}
            {t.nodesCountSuffix}
          </span>
        )}
      </div>

      <ScrollArea className="h-72 rounded-md border border-border bg-muted/20 p-2">
        <div className="flex flex-col gap-1.5">
          {filteredNodes.map((node) => {
            const token = `${node.sourceId}:${node.fingerprint}`
            const removed = draftExcluded.has(token)
            return (
              <div
                key={token}
                className="flex items-center justify-between gap-2 rounded-md border border-border bg-card px-2.5 py-1.5"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span
                      className={`truncate font-medium ${
                        removed
                          ? 'text-muted-foreground line-through'
                          : 'text-foreground'
                      }`}
                    >
                      {node.displayName}
                    </span>
                    <Badge variant={removed ? 'secondary' : 'success'}>
                      {removed ? t.subNodesRemovedStatus : t.subNodesKeepStatus}
                    </Badge>
                  </div>
                  <p className="truncate text-[11px] text-muted-foreground">
                    {node.entryDomain || t.relayNodeSubDefault}
                  </p>
                </div>
                <Button
                  size="sm"
                  variant={removed ? 'outline' : 'ghost'}
                  onClick={() => toggleToken(token)}
                >
                  {removed ? t.subNodesRestoreAction : t.subNodesRemoveAction}
                </Button>
              </div>
            )
          })}
        </div>
      </ScrollArea>

      <div className="flex justify-end gap-2 pt-1">
        <Button variant="outline" onClick={onClose} disabled={saving}>
          {t.cancelBtn}
        </Button>
        <Button
          disabled={saving}
          onClick={() => {
            void handleSave()
          }}
        >
          {saving ? t.savingBtn : t.subNodesDoneBtn}
        </Button>
      </div>
    </div>
  )
}

export function SubscriptionNodesDialog({
  subscription,
  isPostImport,
  excludedRelayNodes,
  onClose,
  onSaveExcluded,
}: SubscriptionNodesDialogProps) {
  const t = useT()
  return (
    <Dialog
      open={subscription !== null}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>
            {isPostImport
              ? t.subNodesDialogImportTitle
              : t.subNodesDialogManageTitle}
          </DialogTitle>
          <DialogDescription>
            {isPostImport
              ? t.subNodesDialogImportDesc
              : t.subNodesDialogManageDesc}
          </DialogDescription>
        </DialogHeader>
        {subscription && (
          <SubscriptionNodesBody
            key={subscription.sourceId}
            subscription={subscription}
            isPostImport={isPostImport}
            excludedRelayNodes={excludedRelayNodes}
            onClose={onClose}
            onSaveExcluded={onSaveExcluded}
          />
        )}
      </DialogContent>
    </Dialog>
  )
}
