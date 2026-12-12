import { Plus } from 'lucide-react'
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
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  buildClaimTargetOptions,
  claimTargetToRuleToken,
} from '@/features/routing/claimTargetHelpers'
import { ProcessPicker } from '@/features/routing/ProcessPicker'
import { useT } from '@/locales/messages'

type QuickRuleKind =
  | 'DOMAIN-SUFFIX'
  | 'DOMAIN'
  | 'DOMAIN-KEYWORD'
  | 'IP-CIDR'
  | 'PROCESS-NAME'
  | 'GEOSITE'

const PLACEHOLDERS: Record<QuickRuleKind, string> = {
  'DOMAIN-SUFFIX': 'example.com',
  DOMAIN: 'api.openai.com',
  'DOMAIN-KEYWORD': 'google',
  'IP-CIDR': '10.0.0.0/8',
  'PROCESS-NAME': 'WeChat.exe',
  GEOSITE: 'category-ads-all',
}

function formatBuiltRule(
  kind: QuickRuleKind,
  rawValue: string,
  action: string,
): string | null {
  const val = rawValue.trim()
  if (!val) {
    return null
  }
  if (kind === 'IP-CIDR') {
    const isV6 = val.includes(':')
    const cidr = val.includes('/') ? val : `${val}/${isV6 ? '128' : '32'}`
    const prefix = isV6 ? 'IP-CIDR6' : 'IP-CIDR'
    return `${prefix},${cidr},${action},no-resolve`
  }
  return `${kind},${val},${action}`
}

interface QuickAddRuleDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  chainExits: ChainExit[]
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  excludedSet: Set<string>
  regularNodes: NodeRef[]
  saving?: boolean
  onAddRule: (ruleLine: string) => void | Promise<void>
}

export function QuickAddRuleDialog({
  open,
  onOpenChange,
  chainExits,
  customGroups,
  subscriptions,
  excludedSet,
  regularNodes,
  saving = false,
  onAddRule,
}: QuickAddRuleDialogProps) {
  const t = useT()
  const [ruleKind, setRuleKind] = useState<QuickRuleKind>('DOMAIN-SUFFIX')
  const [ruleValue, setRuleValue] = useState('')
  const [ruleAction, setRuleAction] = useState('DIRECT')

  const actionOptions = [
    { value: 'DIRECT', label: t.routineTargetDirect },
    { value: 'REJECT', label: t.routineTargetReject },
    ...buildClaimTargetOptions(
      chainExits,
      customGroups,
      subscriptions,
      excludedSet,
      regularNodes,
      t,
    ).map((opt) => ({
      value: claimTargetToRuleToken(opt.target),
      label: opt.label,
    })),
  ]

  const effectiveAction = actionOptions.some((o) => o.value === ruleAction)
    ? ruleAction
    : 'DIRECT'

  const previewLine = formatBuiltRule(ruleKind, ruleValue, effectiveAction)

  const handleOpenChange = (nextOpen: boolean) => {
    if (nextOpen) {
      setRuleValue('')
    }
    onOpenChange(nextOpen)
  }

  const handleSubmit = async () => {
    if (!previewLine || saving) {
      return
    }
    await onAddRule(previewLine)
    setRuleValue('')
    onOpenChange(false)
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle className="text-sm">{t.quickAddRuleTitle}</DialogTitle>
          <DialogDescription>{t.quickAddRuleDesc}</DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-3 text-xs">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.claimMatchKindLabel}
              </span>
              <Select
                value={ruleKind}
                onValueChange={(v) => {
                  setRuleKind(v as QuickRuleKind)
                  setRuleValue('')
                }}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="DOMAIN-SUFFIX">
                    {t.builtinRuleKindDomainSuffix}
                  </SelectItem>
                  <SelectItem value="DOMAIN">
                    {t.builtinRuleKindDomain}
                  </SelectItem>
                  <SelectItem value="DOMAIN-KEYWORD">
                    {t.builtinRuleKindKeyword}
                  </SelectItem>
                  <SelectItem value="IP-CIDR">{t.builtinRuleKindIp}</SelectItem>
                  <SelectItem value="PROCESS-NAME">
                    {t.builtinRuleKindProcess}
                  </SelectItem>
                  <SelectItem value="GEOSITE">
                    {t.builtinRuleKindGeosite}
                  </SelectItem>
                </SelectContent>
              </Select>
            </div>

            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {ruleKind === 'PROCESS-NAME'
                  ? t.claimSelectProcessLabel
                  : t.claimMatchValueLabel}
              </span>
              {ruleKind === 'PROCESS-NAME' ? (
                <ProcessPicker
                  value={ruleValue}
                  onChange={setRuleValue}
                  onSubmitEnter={() => {
                    void handleSubmit()
                  }}
                  align="right"
                />
              ) : (
                <Input
                  value={ruleValue}
                  onChange={(e) => setRuleValue(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      void handleSubmit()
                    }
                  }}
                  placeholder={PLACEHOLDERS[ruleKind]}
                />
              )}
            </div>
          </div>

          <div className="flex flex-col gap-1">
            <span className="font-medium text-foreground">
              {t.quickRuleActionLabel}
            </span>
            <Select value={effectiveAction} onValueChange={setRuleAction}>
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {actionOptions.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          {previewLine && (
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.quickRulePreviewLabel}
              </span>
              <div className="rounded-md border border-border/70 bg-muted/40 px-2.5 py-1.5 font-mono text-xs break-all text-muted-foreground">
                {previewLine}
              </div>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={saving}
              onClick={() => onOpenChange(false)}
            >
              {t.cancelBtn}
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={!previewLine || saving}
              onClick={() => {
                void handleSubmit()
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{saving ? t.savingBtn : t.builtinRuleAddBtn}</span>
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
