import { useMemo, useState } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  CustomProxyGroupType,
  NodeRef,
  SubscriptionSummary,
} from '@/api/chain'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { useT } from '@/locales/messages'

interface ProxyGroupEditorDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  initialGroup: CustomProxyGroup | null
  chainExits: ChainExit[]
  subscriptions: SubscriptionSummary[]
  excludedRelayNodes: string[]
  onSave: (group: CustomProxyGroup) => Promise<boolean>
}

interface EditorFormProps {
  initialGroup: CustomProxyGroup | null
  chainExits: ChainExit[]
  subscriptions: SubscriptionSummary[]
  excludedRelayNodes: string[]
  onClose: () => void
  onSave: (group: CustomProxyGroup) => Promise<boolean>
}

function nodeToken(node: NodeRef): string {
  return `${node.sourceId}:${node.fingerprint}`
}

function ProxyGroupEditorForm({
  initialGroup,
  chainExits,
  subscriptions,
  excludedRelayNodes,
  onClose,
  onSave,
}: EditorFormProps) {
  const t = useT()
  const [name, setName] = useState(initialGroup?.name ?? '')
  const [groupType, setGroupType] = useState<CustomProxyGroupType>(
    initialGroup?.groupType ?? 'url_test',
  )
  const [exitIds, setExitIds] = useState<Set<string>>(
    () => new Set(initialGroup?.exitIds ?? []),
  )
  const [memberTokens, setMemberTokens] = useState<Set<string>>(
    () => new Set((initialGroup?.members ?? []).map(nodeToken)),
  )
  const [query, setQuery] = useState('')
  const [errorMsg, setErrorMsg] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)

  const excludedSet = useMemo(
    () => new Set(excludedRelayNodes),
    [excludedRelayNodes],
  )
  const existingMemberTokens = useMemo(
    () => new Set((initialGroup?.members ?? []).map(nodeToken)),
    [initialGroup],
  )

  const availableNodes = useMemo(() => {
    const q = query.trim().toLowerCase()
    const list: Array<{ subLabel: string; token: string; node: NodeRef }> = []
    for (const sub of subscriptions) {
      for (const node of sub.nodes) {
        const token = nodeToken(node)
        if (excludedSet.has(token) && !existingMemberTokens.has(token)) continue
        if (
          q !== '' &&
          !node.displayName.toLowerCase().includes(q) &&
          !node.entryDomain.toLowerCase().includes(q) &&
          !sub.label.toLowerCase().includes(q)
        ) {
          continue
        }
        list.push({ subLabel: sub.label, token, node })
      }
    }
    return list
  }, [excludedSet, existingMemberTokens, query, subscriptions])

  const allActiveByToken = useMemo(() => {
    const map = new Map<string, NodeRef>()
    for (const sub of subscriptions) {
      for (const node of sub.nodes) {
        const token = nodeToken(node)
        if (!excludedSet.has(token) || existingMemberTokens.has(token)) {
          map.set(token, node)
        }
      }
    }
    return map
  }, [excludedSet, existingMemberTokens, subscriptions])

  const toggleExit = (exitId: string) => {
    setExitIds((prev) => {
      const next = new Set(prev)
      if (next.has(exitId)) next.delete(exitId)
      else next.add(exitId)
      return next
    })
  }

  const toggleMember = (token: string) => {
    setMemberTokens((prev) => {
      const next = new Set(prev)
      if (next.has(token)) next.delete(token)
      else next.add(token)
      return next
    })
  }

  const handleSubmit = async () => {
    const trimmed = name.trim()
    if (!trimmed) {
      setErrorMsg(t.customGroupNeedName)
      return
    }
    const members: NodeRef[] = []
    for (const token of memberTokens) {
      const found = allActiveByToken.get(token)
      if (found) members.push(found)
    }
    const selectedExits = chainExits
      .map((e) => e.id)
      .filter((id) => exitIds.has(id))
    if (selectedExits.length + members.length === 0) {
      setErrorMsg(t.customGroupNeedMember)
      return
    }
    setErrorMsg(null)
    setSaving(true)
    try {
      const ok = await onSave({
        id: initialGroup?.id ?? `cg_${Date.now().toString(36)}`,
        name: trimmed,
        groupType,
        members,
        exitIds: selectedExits,
        url: initialGroup?.url || 'https://cp.cloudflare.com/generate_204',
        interval: initialGroup?.interval || 300,
      })
      if (ok) onClose()
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-3 text-xs">
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            {t.customGroupNameLabel}
          </span>
          <Input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={t.customGroupNamePlaceholder}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            {t.customGroupTypeLabel}
          </span>
          <Select
            value={groupType}
            onValueChange={(v) => setGroupType(v as CustomProxyGroupType)}
          >
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="url_test">
                {t.customGroupTypeUrlTest}
              </SelectItem>
              <SelectItem value="fallback">
                {t.customGroupTypeFallback}
              </SelectItem>
              <SelectItem value="select">{t.customGroupTypeSelect}</SelectItem>
              <SelectItem value="load_balance">
                {t.customGroupTypeLoadBalance}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>

      {chainExits.length > 0 && (
        <div className="flex flex-col gap-1.5">
          <span className="font-medium text-foreground">
            {t.customGroupExitsLabel} ({exitIds.size})
          </span>
          <div className="flex flex-wrap gap-1.5">
            {chainExits.map((exit) => {
              const checked = exitIds.has(exit.id)
              return (
                <button
                  key={exit.id}
                  type="button"
                  onClick={() => toggleExit(exit.id)}
                  className={`rounded-md border px-2.5 py-1 text-[11px] transition-colors ${
                    checked
                      ? 'border-primary bg-primary/15 font-medium text-foreground'
                      : 'border-border bg-muted/40 text-muted-foreground hover:text-foreground'
                  }`}
                >
                  {exit.displayName}
                </button>
              )
            })}
          </div>
        </div>
      )}

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <span className="font-medium text-foreground">
            {t.customGroupNodesLabel} ({memberTokens.size})
          </span>
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.subNodesSearchPlaceholder}
            className="h-7 w-48 text-xs"
          />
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
                      onChange={() => toggleMember(token)}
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

      {errorMsg && <p className="text-[11px] text-destructive">{errorMsg}</p>}

      <div className="flex justify-end gap-2 pt-1">
        <Button variant="outline" onClick={onClose} disabled={saving}>
          {t.cancelBtn}
        </Button>
        <Button
          disabled={saving}
          onClick={() => {
            void handleSubmit()
          }}
        >
          {saving ? t.savingBtn : t.customGroupSaveBtn}
        </Button>
      </div>
    </div>
  )
}

export function ProxyGroupEditorDialog({
  open,
  onOpenChange,
  initialGroup,
  chainExits,
  subscriptions,
  excludedRelayNodes,
  onSave,
}: ProxyGroupEditorDialogProps) {
  const t = useT()
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {initialGroup
              ? t.customGroupDialogEditTitle
              : t.customGroupDialogCreateTitle}
          </DialogTitle>
        </DialogHeader>
        {open && (
          <ProxyGroupEditorForm
            key={initialGroup?.id ?? 'new'}
            initialGroup={initialGroup}
            chainExits={chainExits}
            subscriptions={subscriptions}
            excludedRelayNodes={excludedRelayNodes}
            onClose={() => onOpenChange(false)}
            onSave={onSave}
          />
        )}
      </DialogContent>
    </Dialog>
  )
}
