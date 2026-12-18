import { Plus, RotateCcw } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  CustomProxyGroup,
  NodeRef,
  SubscriptionSummary,
} from '@/api/chain'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Textarea } from '@/components/ui/input'
import { DEFAULT_CN_DIRECT_RULES } from '@/features/routing/claimTargetHelpers'
import { QuickAddRuleDialog } from '@/features/routing/QuickAddRuleDialog'
import { useT } from '@/locales/messages'

interface CnDirectRulesDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  rules: string[] | null
  chainExits: ChainExit[]
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  excludedSet: Set<string>
  regularNodes: NodeRef[]
  saving: boolean
  onSaveRules: (next: string[] | null) => Promise<void>
}

function CnDirectRulesEditor({
  rules,
  chainExits,
  customGroups,
  subscriptions,
  excludedSet,
  regularNodes,
  saving,
  onSaveRules,
  onClose,
}: Omit<CnDirectRulesDialogProps, 'open' | 'onOpenChange'> & {
  onClose: () => void
}) {
  const t = useT()
  const [text, setText] = useState(() =>
    (rules ?? DEFAULT_CN_DIRECT_RULES).join('\n'),
  )
  const [quickAddOpen, setQuickAddOpen] = useState(false)

  const handleAppendRule = (line: string) => {
    const existing = text
      .split(/\r?\n/)
      .map((item) => item.trim())
      .filter((item) => item !== '')
    setText([line, ...existing].join('\n'))
  }

  const handleReset = () => {
    void onSaveRules(null).then(() => onClose())
  }

  const handleSave = () => {
    const parsed = text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line !== '')
    void onSaveRules(parsed).then(() => onClose())
  }

  return (
    <>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle className="text-sm">{t.cnRulesTitle}</DialogTitle>
          <DialogDescription>{t.cnRulesDomainDesc}</DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-medium text-foreground">
              {t.builtinRuleRawLabel}
            </span>
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => setQuickAddOpen(true)}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{t.quickAddRuleBtn}</span>
            </Button>
          </div>
          <Textarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            className="min-h-64 font-mono text-xs"
            placeholder={DEFAULT_CN_DIRECT_RULES.join('\n')}
          />
        </div>

        <div className="flex items-center justify-between gap-2 pt-1">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={saving}
            onClick={handleReset}
          >
            <RotateCcw className="h-3.5 w-3.5" />
            <span>{t.restoreDefaultBtn}</span>
          </Button>
          <div className="flex gap-2">
            <Button type="button" size="sm" variant="ghost" onClick={onClose}>
              {t.cancelBtn}
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={saving}
              onClick={handleSave}
            >
              {saving ? t.savingBtn : t.saveRulesBtn}
            </Button>
          </div>
        </div>
      </DialogContent>

      <QuickAddRuleDialog
        open={quickAddOpen}
        onOpenChange={setQuickAddOpen}
        chainExits={chainExits}
        customGroups={customGroups}
        subscriptions={subscriptions}
        excludedSet={excludedSet}
        regularNodes={regularNodes}
        onAddRule={handleAppendRule}
      />
    </>
  )
}

export function CnDirectRulesDialog({
  open,
  onOpenChange,
  ...rest
}: CnDirectRulesDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? (
        <CnDirectRulesEditor {...rest} onClose={() => onOpenChange(false)} />
      ) : null}
    </Dialog>
  )
}
