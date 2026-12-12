import { Pencil, Plus, RefreshCw, Trash2 } from 'lucide-react'
import { useEffect, useState } from 'react'

import {
  type CustomProxyGroup,
  getRuleSetStatuses,
  type NodeRef,
  refreshRuleSet,
  type RuleSetBehavior,
  type RuleSetConfig,
  type RuleSetRuntimeStatus,
  type SubscriptionSummary,
} from '@/api/chain'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { RoutineTargetSelect } from '@/features/routing/RoutineTargetSelect'
import { RuleSetEditorDialog } from '@/features/routing/RuleSetEditorDialog'
import { type MessageMap, useT } from '@/locales/messages'

interface RuleSetsPanelProps {
  ruleSets: RuleSetConfig[]
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  regularNodes: NodeRef[]
  saving: boolean
  onChange: (next: RuleSetConfig[]) => void
  onSaveImmediate: (next: RuleSetConfig[]) => Promise<void>
}

function behaviorLabel(b: RuleSetBehavior, t: MessageMap): string {
  switch (b) {
    case 'domain':
      return t.ruleSetBehaviorDomain
    case 'ipcidr':
      return t.ruleSetBehaviorIpcidr
    case 'classical':
      return t.ruleSetBehaviorClassical
  }
}

export function RuleSetsPanel({
  ruleSets,
  customGroups,
  subscriptions,
  regularNodes,
  saving,
  onChange,
  onSaveImmediate,
}: RuleSetsPanelProps) {
  const t = useT()
  const [statuses, setStatuses] = useState<
    Record<string, RuleSetRuntimeStatus>
  >({})
  const [refreshingId, setRefreshingId] = useState<string | null>(null)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [editing, setEditing] = useState<RuleSetConfig | null>(null)

  const enabledKey = ruleSets
    .filter((r) => r.enabled)
    .map((r) => `${r.id}:${r.url}`)
    .join('|')

  useEffect(() => {
    if (!enabledKey) {
      return
    }
    let cancelled = false
    void getRuleSetStatuses()
      .then((res) => {
        if (!cancelled) {
          setStatuses(res)
        }
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [enabledKey])

  const handleRefresh = async (id: string) => {
    setRefreshingId(id)
    try {
      const next = await refreshRuleSet(id)
      if (next) {
        setStatuses((prev) => ({ ...prev, [id]: next }))
      }
    } catch {
      // Refresh errors surface silently on status badge when core is stopped.
    } finally {
      setRefreshingId(null)
    }
  }

  const handleSaveOne = async (item: RuleSetConfig) => {
    const exists = ruleSets.some((r) => r.id === item.id)
    const next = exists
      ? ruleSets.map((r) => (r.id === item.id ? item : r))
      : [...ruleSets, item]
    onChange(next)
    await onSaveImmediate(next)
  }

  const handleDelete = async (id: string) => {
    const next = ruleSets.filter((r) => r.id !== id)
    onChange(next)
    await onSaveImmediate(next)
  }

  const existingIds = new Set(ruleSets.map((r) => r.id))

  return (
    <div className="flex flex-col gap-2.5 rounded-lg border border-border p-3.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <p className="text-sm font-medium text-foreground">
            {t.ruleSetsTitle}
          </p>
          <p className="text-xs text-muted-foreground">{t.ruleSetsDesc}</p>
        </div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          onClick={() => {
            setEditing(null)
            setDialogOpen(true)
          }}
        >
          <Plus className="h-3.5 w-3.5" />
          <span>{t.ruleSetsAddBtn}</span>
        </Button>
      </div>

      {ruleSets.length === 0 ? (
        <p className="rounded border border-dashed border-border p-3 text-center text-xs text-muted-foreground">
          {t.ruleSetsEmpty}
        </p>
      ) : (
        <div className="flex flex-col gap-2">
          {ruleSets.map((rs) => {
            const st = statuses[rs.id]
            return (
              <div
                key={rs.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border/70 bg-background/50 px-3 py-2"
              >
                <div className="flex min-w-0 flex-1 items-center gap-2.5">
                  <Switch
                    checked={rs.enabled}
                    onCheckedChange={(enabled) =>
                      onChange(
                        ruleSets.map((item) =>
                          item.id === rs.id ? { ...item, enabled } : item,
                        ),
                      )
                    }
                  />
                  <div className="min-w-0">
                    <p className="truncate text-xs font-medium text-foreground">
                      {rs.name}
                    </p>
                    <p className="truncate text-[11px] text-muted-foreground">
                      {rs.format.toUpperCase()} ·{' '}
                      {behaviorLabel(rs.behavior, t)}
                      {st
                        ? ` · ${st.ruleCount.toLocaleString()}${t.ruleSetRulesCountSuffix}`
                        : ''}
                    </p>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <RoutineTargetSelect
                    value={rs.target}
                    customGroups={customGroups}
                    subscriptions={subscriptions}
                    regularNodes={regularNodes}
                    disabled={!rs.enabled}
                    onChange={(target) =>
                      onChange(
                        ruleSets.map((item) =>
                          item.id === rs.id ? { ...item, target } : item,
                        ),
                      )
                    }
                  />
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    disabled={!rs.enabled || refreshingId === rs.id}
                    title={t.ruleSetRefreshTip}
                    onClick={() => void handleRefresh(rs.id)}
                  >
                    <RefreshCw
                      className={`h-3.5 w-3.5 ${refreshingId === rs.id ? 'animate-spin' : ''}`}
                    />
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      setEditing(rs)
                      setDialogOpen(true)
                    }}
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    disabled={saving}
                    onClick={() => void handleDelete(rs.id)}
                  >
                    <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              </div>
            )
          })}
        </div>
      )}

      <RuleSetEditorDialog
        key={`${dialogOpen ? 'open' : 'closed'}:${editing?.id ?? 'new'}`}
        open={dialogOpen}
        editing={editing}
        existingIds={existingIds}
        customGroups={customGroups}
        subscriptions={subscriptions}
        regularNodes={regularNodes}
        saving={saving}
        onOpenChange={setDialogOpen}
        onSaveRuleSet={handleSaveOne}
      />
    </div>
  )
}
