import { Plus } from 'lucide-react'
import { useState } from 'react'

import type {
  CustomProxyGroup,
  NodeRef,
  RoutineRuleTarget,
  RuleSetBehavior,
  RuleSetConfig,
  RuleSetFormat,
  SubscriptionSummary,
} from '@/api/chain'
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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { RoutineTargetSelect } from '@/features/routing/RoutineTargetSelect'
import {
  buildCuratedRuleSetConfig,
  CURATED_RULE_SETS,
  inferRuleSetFormat,
} from '@/features/routing/ruleSetCatalog'
import { useT } from '@/locales/messages'

interface RuleSetEditorDialogProps {
  open: boolean
  editing: RuleSetConfig | null
  existingIds: Set<string>
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  regularNodes: NodeRef[]
  saving: boolean
  onOpenChange: (open: boolean) => void
  onSaveRuleSet: (item: RuleSetConfig) => Promise<void>
}

export function RuleSetEditorDialog({
  open,
  editing,
  existingIds,
  customGroups,
  subscriptions,
  regularNodes,
  saving,
  onOpenChange,
  onSaveRuleSet,
}: RuleSetEditorDialogProps) {
  const t = useT()
  const [tab, setTab] = useState<'catalog' | 'custom'>(
    editing ? 'custom' : 'catalog',
  )
  const [name, setName] = useState(editing?.name ?? '')
  const [url, setUrl] = useState(editing?.url ?? '')
  const [behavior, setBehavior] = useState<RuleSetBehavior>(
    editing?.behavior ?? 'domain',
  )
  const [format, setFormat] = useState<RuleSetFormat>(editing?.format ?? 'mrs')
  const [target, setTarget] = useState<RoutineRuleTarget>(
    editing?.target ?? { kind: 'defaultOutbound' },
  )
  const [hours, setHours] = useState(
    String(Math.max(1, Math.round((editing?.interval ?? 86_400) / 3600))),
  )
  const [error, setError] = useState<string | null>(null)

  const handleSaveCustom = async () => {
    const cleanUrl = url.trim()
    const cleanName = name.trim() || 'RuleSet'
    if (
      !(cleanUrl.startsWith('http://') || cleanUrl.startsWith('https://')) ||
      /\s/.test(cleanUrl)
    ) {
      setError(t.ruleSetInvalidUrl)
      return
    }
    const parsedHours = Math.max(1, Number.parseInt(hours, 10) || 24)
    const item: RuleSetConfig = {
      id: editing?.id ?? `rs_${Date.now().toString(36)}`,
      name: cleanName,
      enabled: editing?.enabled ?? true,
      url: cleanUrl,
      behavior,
      format,
      target,
      interval: parsedHours * 3600,
    }
    await onSaveRuleSet(item)
    onOpenChange(false)
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle className="text-sm">
            {editing ? t.ruleSetEditTitle : t.ruleSetNewTitle}
          </DialogTitle>
          <DialogDescription>{t.ruleSetsDesc}</DialogDescription>
        </DialogHeader>

        {!editing && (
          <div className="flex gap-1.5">
            <Button
              type="button"
              size="sm"
              variant={tab === 'catalog' ? 'default' : 'outline'}
              onClick={() => setTab('catalog')}
            >
              {t.ruleSetCatalogTab}
            </Button>
            <Button
              type="button"
              size="sm"
              variant={tab === 'custom' ? 'default' : 'outline'}
              onClick={() => setTab('custom')}
            >
              {t.ruleSetCustomTab}
            </Button>
          </div>
        )}

        {!editing && tab === 'catalog' ? (
          <ScrollArea className="h-72 rounded-md border border-border p-2.5">
            <div className="flex flex-col gap-2">
              {CURATED_RULE_SETS.map((entry) => {
                const added = existingIds.has(entry.id)
                return (
                  <div
                    key={entry.id}
                    className="flex items-center justify-between gap-3 rounded-md border border-border/70 bg-background/60 px-3 py-2 text-xs"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-medium text-foreground">
                        {t[entry.nameKey]}
                      </p>
                      <p className="truncate font-mono text-[11px] text-muted-foreground">
                        {entry.format.toUpperCase()} · {entry.behavior}
                      </p>
                    </div>
                    {added ? (
                      <Badge variant="secondary">{t.ruleSetAddedBadge}</Badge>
                    ) : (
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={saving}
                        onClick={() =>
                          void onSaveRuleSet(
                            buildCuratedRuleSetConfig(entry, t),
                          )
                        }
                      >
                        <Plus className="h-3 w-3" />
                        <span>{t.ruleSetAddOneBtn}</span>
                      </Button>
                    )}
                  </div>
                )
              })}
            </div>
          </ScrollArea>
        ) : (
          <div className="flex flex-col gap-3 text-xs">
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.ruleSetNameLabel}
              </span>
              <Input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="MetaCubeX CN"
              />
            </div>

            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.ruleSetUrlLabel}
              </span>
              <Input
                value={url}
                onChange={(e) => {
                  const next = e.target.value
                  setUrl(next)
                  setFormat(inferRuleSetFormat(next))
                  setError(null)
                }}
                placeholder="https://raw.githubusercontent.com/.../cn.mrs"
                className="font-mono text-xs"
              />
            </div>

            <div className="grid grid-cols-3 gap-2.5">
              <div className="flex flex-col gap-1">
                <span className="font-medium text-foreground">
                  {t.ruleSetBehaviorLabel}
                </span>
                <Select
                  value={behavior}
                  onValueChange={(v) => setBehavior(v as RuleSetBehavior)}
                >
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="domain">
                      {t.ruleSetBehaviorDomain}
                    </SelectItem>
                    <SelectItem value="ipcidr">
                      {t.ruleSetBehaviorIpcidr}
                    </SelectItem>
                    <SelectItem value="classical">
                      {t.ruleSetBehaviorClassical}
                    </SelectItem>
                  </SelectContent>
                </Select>
              </div>

              <div className="flex flex-col gap-1">
                <span className="font-medium text-foreground">
                  {t.ruleSetFormatLabel}
                </span>
                <Select
                  value={format}
                  onValueChange={(v) => setFormat(v as RuleSetFormat)}
                >
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="mrs">MRS</SelectItem>
                    <SelectItem value="yaml">YAML</SelectItem>
                    <SelectItem value="text">Text</SelectItem>
                  </SelectContent>
                </Select>
              </div>

              <div className="flex flex-col gap-1">
                <span className="font-medium text-foreground">
                  {t.ruleSetIntervalLabel}
                </span>
                <Input
                  type="number"
                  min={1}
                  value={hours}
                  onChange={(e) => setHours(e.target.value)}
                />
              </div>
            </div>

            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.ruleSetTargetLabel}
              </span>
              <RoutineTargetSelect
                value={target}
                customGroups={customGroups}
                subscriptions={subscriptions}
                regularNodes={regularNodes}
                onChange={setTarget}
              />
            </div>

            {error && <p className="text-[11px] text-destructive">{error}</p>}

            <div className="flex justify-end gap-2 pt-1">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                onClick={() => onOpenChange(false)}
              >
                {t.cancelBtn}
              </Button>
              <Button
                type="button"
                size="sm"
                disabled={saving}
                onClick={() => void handleSaveCustom()}
              >
                {saving ? t.savingBtn : t.saveRulesBtn}
              </Button>
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}
