import { ChevronDown, ChevronRight, Eye } from 'lucide-react'
import { useState } from 'react'

import type {
  CustomProxyGroup,
  NodeRef,
  RoutineRuleTarget,
  SubGroupRulePolicy,
  SubscriptionRulePolicy,
  SubscriptionSummary,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { RoutineTargetSelect } from '@/features/routing/RoutineTargetSelect'
import { SubscriptionRulesPreviewDialog } from '@/features/routing/SubscriptionRulesPreviewDialog'
import { useT } from '@/locales/messages'

interface SubscriptionRulesPanelProps {
  policies: SubscriptionRulePolicy[]
  subscriptions: SubscriptionSummary[]
  customGroups: CustomProxyGroup[]
  regularNodes: NodeRef[]
  onChange: (next: SubscriptionRulePolicy[]) => void
}

function mergePolicy(
  sub: SubscriptionSummary,
  existing: SubscriptionRulePolicy | undefined,
): SubscriptionRulePolicy {
  const specializedGroups: SubGroupRulePolicy[] =
    sub.extractedRules.specializedGroups.map((sg) => {
      const prev = existing?.specializedGroups.find(
        (g) => g.groupName === sg.groupName,
      )
      return (
        prev ?? {
          groupName: sg.groupName,
          enabled: false,
          target: {
            kind: 'sourceGroup',
            source_id: sub.sourceId,
            group_name: sg.groupName,
          },
        }
      )
    })
  return {
    sourceId: sub.sourceId,
    enabled: existing?.enabled ?? false,
    enableDirect: existing?.enableDirect ?? false,
    enableReject: existing?.enableReject ?? false,
    specializedGroups,
    genericMainEnabled: existing?.genericMainEnabled ?? false,
    genericMainTarget: existing?.genericMainTarget ?? {
      kind: 'defaultOutbound',
    },
  }
}

export function SubscriptionRulesPanel({
  policies,
  subscriptions,
  customGroups,
  regularNodes,
  onChange,
}: SubscriptionRulesPanelProps) {
  const t = useT()
  const activeCount = policies.filter((p) => p.enabled).length
  const [expanded, setExpanded] = useState(activeCount > 0)
  const [previewTarget, setPreviewTarget] = useState<{
    sourceId: string
    label: string
  } | null>(null)

  const subsWithRules = subscriptions.filter((sub) => {
    const r = sub.extractedRules
    return (
      r.directCount +
        r.rejectCount +
        r.specializedGroups.length +
        r.sourceNodeCount +
        r.genericProxyCount >
      0
    )
  })

  const updatePolicy = (
    sub: SubscriptionSummary,
    updater: (cur: SubscriptionRulePolicy) => SubscriptionRulePolicy,
  ) => {
    const existingMap = new Map(policies.map((p) => [p.sourceId, p]))
    const nextList: SubscriptionRulePolicy[] = subsWithRules.map((s) => {
      const merged = mergePolicy(s, existingMap.get(s.sourceId))
      return s.sourceId === sub.sourceId ? updater(merged) : merged
    })
    onChange(nextList)
  }

  return (
    <div className="flex flex-col gap-2.5 rounded-lg border border-border p-3.5">
      <button
        type="button"
        onClick={() => setExpanded((prev) => !prev)}
        className="flex w-full items-center justify-between gap-2 text-left"
      >
        <div>
          <div className="flex items-center gap-2">
            {expanded ? (
              <ChevronDown className="h-4 w-4 text-muted-foreground" />
            ) : (
              <ChevronRight className="h-4 w-4 text-muted-foreground" />
            )}
            <p className="text-sm font-medium text-foreground">
              {t.subRulesTitle}
            </p>
            <Badge variant="outline" className="text-[10px]">
              {activeCount > 0
                ? `${t.subRulesCollapsedActivePrefix}${activeCount}${t.subRulesCollapsedActiveSuffix}`
                : t.subRulesCollapsedOff}
            </Badge>
          </div>
          <p className="pl-6 text-xs text-muted-foreground">{t.subRulesDesc}</p>
        </div>
      </button>

      {expanded &&
        (subsWithRules.length === 0 ? (
          <p className="py-2 text-xs text-muted-foreground">
            {t.subRulesEmpty}
          </p>
        ) : (
          <div className="flex flex-col gap-2.5">
            {subsWithRules.map((sub) => {
              const summary = sub.extractedRules
              const policy = mergePolicy(
                sub,
                policies.find((p) => p.sourceId === sub.sourceId),
              )
              return (
                <div
                  key={sub.sourceId}
                  className="flex flex-col gap-2.5 rounded-md border border-border/80 bg-background/50 p-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2.5">
                      <Switch
                        checked={policy.enabled}
                        onCheckedChange={(enabled) =>
                          updatePolicy(sub, (cur) => ({ ...cur, enabled }))
                        }
                      />
                      <span className="text-xs font-semibold text-foreground">
                        {sub.label}
                      </span>
                      <Badge variant="outline" className="text-[10px]">
                        DIRECT {summary.directCount} · REJECT{' '}
                        {summary.rejectCount}
                      </Badge>
                    </div>
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      onClick={() =>
                        setPreviewTarget({
                          sourceId: sub.sourceId,
                          label: sub.label,
                        })
                      }
                    >
                      <Eye className="h-3 w-3" />
                      <span>{t.subRulesPreviewBtn}</span>
                    </Button>
                  </div>

                  {policy.enabled && (
                    <div className="flex flex-col gap-2 border-t border-border/60 pt-2">
                      <div className="flex flex-wrap gap-4">
                        {summary.rejectCount > 0 && (
                          <label className="flex items-center gap-2 text-xs text-foreground">
                            <Switch
                              checked={policy.enableReject}
                              onCheckedChange={(enableReject) =>
                                updatePolicy(sub, (cur) => ({
                                  ...cur,
                                  enableReject,
                                }))
                              }
                            />
                            <span>
                              {t.subRulesEnableRejectPrefix}
                              {summary.rejectCount}
                              {t.subRulesCountSuffix}
                            </span>
                          </label>
                        )}
                        {summary.directCount > 0 && (
                          <label className="flex items-center gap-2 text-xs text-foreground">
                            <Switch
                              checked={policy.enableDirect}
                              onCheckedChange={(enableDirect) =>
                                updatePolicy(sub, (cur) => ({
                                  ...cur,
                                  enableDirect,
                                }))
                              }
                            />
                            <span>
                              {t.subRulesEnableDirectPrefix}
                              {summary.directCount}
                              {t.subRulesCountSuffix}
                            </span>
                          </label>
                        )}
                      </div>

                      {summary.specializedGroups.map((sg) => {
                        const sgPolicy = policy.specializedGroups.find(
                          (g) => g.groupName === sg.groupName,
                        )
                        if (!sgPolicy) return null
                        const updateSg = (patch: Partial<SubGroupRulePolicy>) =>
                          updatePolicy(sub, (cur) => ({
                            ...cur,
                            specializedGroups: cur.specializedGroups.map((g) =>
                              g.groupName === sg.groupName
                                ? { ...g, ...patch }
                                : g,
                            ),
                          }))
                        return (
                          <div
                            key={sg.groupName}
                            className="flex flex-wrap items-center justify-between gap-2 rounded border border-border/60 px-2.5 py-1.5"
                          >
                            <div className="flex items-center gap-2 text-xs">
                              <Switch
                                checked={sgPolicy.enabled}
                                onCheckedChange={(enabled) =>
                                  updateSg({ enabled })
                                }
                              />
                              <span className="font-medium text-foreground">
                                {t.subRulesSpecializedTitle} · {sg.groupName}
                              </span>
                              <Badge
                                variant="secondary"
                                className="text-[10px]"
                              >
                                {sg.ruleCount}
                              </Badge>
                            </div>
                            <RoutineTargetSelect
                              value={sgPolicy.target}
                              customGroups={customGroups}
                              subscriptions={subscriptions}
                              regularNodes={regularNodes}
                              disabled={!sgPolicy.enabled}
                              onChange={(target: RoutineRuleTarget) =>
                                updateSg({ target })
                              }
                            />
                          </div>
                        )
                      })}

                      {summary.genericMainGroup &&
                        summary.genericProxyCount > 0 && (
                          <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-border/60 px-2.5 py-1.5">
                            <div className="min-w-0 flex-1">
                              <div className="flex items-center gap-2 text-xs">
                                <Switch
                                  checked={policy.genericMainEnabled}
                                  onCheckedChange={(genericMainEnabled) =>
                                    updatePolicy(sub, (cur) => ({
                                      ...cur,
                                      genericMainEnabled,
                                    }))
                                  }
                                />
                                <span className="font-medium text-foreground">
                                  {t.subRulesGenericMainTitle}
                                  {summary.genericMainGroup} ·{' '}
                                  {summary.genericProxyCount}
                                  {t.subRulesCountSuffix}
                                </span>
                              </div>
                              <p className="mt-0.5 text-[11px] text-muted-foreground">
                                {t.subRulesGenericMainHint}
                              </p>
                            </div>
                            <RoutineTargetSelect
                              value={policy.genericMainTarget}
                              customGroups={customGroups}
                              subscriptions={subscriptions}
                              regularNodes={regularNodes}
                              disabled={!policy.genericMainEnabled}
                              onChange={(genericMainTarget) =>
                                updatePolicy(sub, (cur) => ({
                                  ...cur,
                                  genericMainTarget,
                                }))
                              }
                            />
                          </div>
                        )}

                      {(summary.sourceNodeCount > 0 ||
                        summary.skippedCount > 0) && (
                        <p className="text-[11px] text-muted-foreground">
                          {summary.sourceNodeCount > 0 &&
                            `${t.subRulesSourceNodesHintPrefix}${summary.sourceNodeCount}${t.subRulesSourceNodesHintSuffix}`}
                          {summary.sourceNodeCount > 0 &&
                          summary.skippedCount > 0
                            ? ' · '
                            : ''}
                          {summary.skippedCount > 0 &&
                            `${t.subRulesSkippedHintPrefix}${summary.skippedCount}${t.subRulesSkippedHintSuffix}`}
                        </p>
                      )}
                    </div>
                  )}
                </div>
              )
            })}
          </div>
        ))}

      <SubscriptionRulesPreviewDialog
        key={previewTarget?.sourceId ?? 'closed'}
        sourceId={previewTarget?.sourceId ?? null}
        label={previewTarget?.label ?? ''}
        onOpenChange={(open) => {
          if (!open) setPreviewTarget(null)
        }}
      />
    </div>
  )
}
