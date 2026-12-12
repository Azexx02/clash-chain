import { Pencil } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  Layer2Engine,
  NodeRef,
  RuleSetConfig,
  SubscriptionRulePolicy,
  SubscriptionSummary,
} from '@/api/chain'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { CnDirectRulesDialog } from '@/features/routing/CnDirectRulesDialog'
import { RuleSetsPanel } from '@/features/routing/RuleSetsPanel'
import { SubscriptionRulesPanel } from '@/features/routing/SubscriptionRulesPanel'
import { useT } from '@/locales/messages'

interface BuiltinLayer2EditorProps {
  engine: Extract<Layer2Engine, { type: 'builtin' }>
  chainExits: ChainExit[]
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  excludedSet: Set<string>
  regularNodes: NodeRef[]
  saving: boolean
  onSave: (next: Layer2Engine) => Promise<void>
}

export function BuiltinLayer2Editor({
  engine,
  chainExits,
  customGroups,
  subscriptions,
  excludedSet,
  regularNodes,
  saving,
  onSave,
}: BuiltinLayer2EditorProps) {
  const t = useT()
  const [cnDirect, setCnDirect] = useState(engine.cn_direct)
  const [cnRulesOpen, setCnRulesOpen] = useState(false)
  const [directText, setDirectText] = useState(engine.custom_direct.join('\n'))
  const [rejectText, setRejectText] = useState(engine.custom_reject.join('\n'))
  const [ruleSets, setRuleSets] = useState<RuleSetConfig[]>(engine.rule_sets)
  const [subscriptionPolicies, setSubscriptionPolicies] = useState<
    SubscriptionRulePolicy[]
  >(engine.subscription_policies)

  const parseLines = (raw: string) =>
    raw
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line !== '')

  const buildPayload = (
    nextCnRules: string[] | null,
    nextRuleSets = ruleSets,
  ): Layer2Engine => ({
    type: 'builtin',
    cn_direct: cnDirect,
    cn_direct_rules: nextCnRules,
    custom_direct: parseLines(directText),
    custom_reject: parseLines(rejectText),
    rule_sets: nextRuleSets,
    subscription_policies: subscriptionPolicies,
  })

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-4 rounded-lg border border-border px-3.5 py-2.5">
        <div>
          <p className="text-sm font-medium text-foreground">
            {t.cnDirectTitle}
          </p>
          <p className="text-xs text-muted-foreground">
            {t.cnDirectDesc}
            {engine.cn_direct_rules
              ? `${t.cnDirectCustomCountPrefix}${engine.cn_direct_rules.length}${t.cnDirectCustomCountSuffix}`
              : ''}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2.5">
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => setCnRulesOpen(true)}
          >
            <Pencil className="h-3 w-3" />
            <span>{t.editRulesBtn}</span>
          </Button>
          <Switch checked={cnDirect} onCheckedChange={setCnDirect} />
        </div>
      </div>

      <RuleSetsPanel
        ruleSets={ruleSets}
        customGroups={customGroups}
        subscriptions={subscriptions}
        regularNodes={regularNodes}
        saving={saving}
        onChange={setRuleSets}
        onSaveImmediate={(next) =>
          onSave(buildPayload(engine.cn_direct_rules, next))
        }
      />

      <SubscriptionRulesPanel
        policies={subscriptionPolicies}
        subscriptions={subscriptions}
        customGroups={customGroups}
        regularNodes={regularNodes}
        onChange={setSubscriptionPolicies}
      />

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-foreground">
            {t.customDirectLabel}
          </span>
          <Textarea
            value={directText}
            onChange={(e) => setDirectText(e.target.value)}
            placeholder={'internal.corp\n10.0.0.0/8'}
            className="min-h-28 font-mono text-xs"
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-foreground">
            {t.customRejectLabel}
          </span>
          <Textarea
            value={rejectText}
            onChange={(e) => setRejectText(e.target.value)}
            placeholder="ads.example.com"
            className="min-h-28 font-mono text-xs"
          />
        </div>
      </div>

      <div className="flex justify-end">
        <Button
          size="sm"
          disabled={saving}
          onClick={() => void onSave(buildPayload(engine.cn_direct_rules))}
        >
          {saving ? t.savingBtn : t.saveLayer2Btn}
        </Button>
      </div>

      <CnDirectRulesDialog
        open={cnRulesOpen}
        onOpenChange={setCnRulesOpen}
        rules={engine.cn_direct_rules}
        chainExits={chainExits}
        customGroups={customGroups}
        subscriptions={subscriptions}
        excludedSet={excludedSet}
        regularNodes={regularNodes}
        saving={saving}
        onSaveRules={(nextRules) => onSave(buildPayload(nextRules))}
      />
    </div>
  )
}
