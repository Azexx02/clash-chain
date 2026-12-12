import { Plus } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  ClaimMatch,
  CustomProxyGroup,
  FailPolicy,
  Layer1Claim,
  NodeRef,
  ServicePackId,
  SubscriptionSummary,
} from '@/api/chain'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { buildClaimTargetOptions } from '@/features/routing/claimTargetHelpers'
import { ProcessPicker } from '@/features/routing/ProcessPicker'
import { useT } from '@/locales/messages'

type MatchKind = ClaimMatch['type']

const SERVICE_PACKS: Array<{ id: ServicePackId; label: string }> = [
  { id: 'open_ai', label: 'OpenAI / ChatGPT' },
  { id: 'anthropic', label: 'Anthropic / Claude' },
  { id: 'google_ai', label: 'Google AI / Gemini' },
  { id: 'github', label: 'GitHub' },
  { id: 'telegram', label: 'Telegram' },
  { id: 'corporate_ssh', label: 'Corporate SSH' },
]

interface ClaimFormDialogProps {
  chainExits: ChainExit[]
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  excludedSet: Set<string>
  regularNodes: NodeRef[]
  onCreateClaim: (claim: Layer1Claim) => Promise<boolean>
}

function buildMatchRule(
  kind: MatchKind,
  value: string,
  pack: ServicePackId,
): ClaimMatch | null {
  if (kind === 'servicePack') {
    return { type: 'servicePack', value: pack }
  }
  const trimmed = value.trim()
  if (!trimmed) {
    return null
  }
  switch (kind) {
    case 'process':
      return { type: 'process', value: trimmed }
    case 'domain':
      return { type: 'domain', value: trimmed }
    case 'ip':
      return { type: 'ip', value: trimmed }
  }
}

export function ClaimFormDialog({
  chainExits,
  customGroups,
  subscriptions,
  excludedSet,
  regularNodes,
  onCreateClaim,
}: ClaimFormDialogProps) {
  const t = useT()
  const [open, setOpen] = useState(false)
  const targetOptions = buildClaimTargetOptions(
    chainExits,
    customGroups,
    subscriptions,
    excludedSet,
    regularNodes,
    t,
  )
  const defaultTargetKey = targetOptions[0]?.key ?? ''

  const [name, setName] = useState('')
  const [matchKind, setMatchKind] = useState<MatchKind>('domain')
  const [matchValue, setMatchValue] = useState('')
  const [servicePack, setServicePack] = useState<ServicePackId>('open_ai')
  const [targetKey, setTargetKey] = useState(defaultTargetKey)
  const [failPolicy, setFailPolicy] = useState<FailPolicy>('fail_closed')
  const [saving, setSaving] = useState(false)

  const effectiveKey = targetOptions.some((o) => o.key === targetKey)
    ? targetKey
    : defaultTargetKey
  const selectedTarget = targetOptions.find((o) => o.key === effectiveKey)

  const handleTargetChange = (nextKey: string) => {
    setTargetKey(nextKey)
    const chosen = targetOptions.find((o) => o.key === nextKey)
    if (chosen) {
      setFailPolicy(
        chosen.target.kind === 'chainExit' ? 'fail_closed' : 'fail_open',
      )
    }
  }

  const handleSubmit = async () => {
    const matchRule = buildMatchRule(matchKind, matchValue, servicePack)
    if (!selectedTarget || !matchRule) {
      return
    }
    const label =
      name.trim() ||
      (matchKind === 'servicePack'
        ? `${t.matchServicePack}${servicePack}`
        : `${matchKind}:${matchValue.trim()}`)
    const claim: Layer1Claim = {
      id: `claim_${Date.now().toString(36)}`,
      name: label,
      enabled: true,
      matchRule,
      target: selectedTarget.target,
      failPolicy:
        selectedTarget.target.kind === 'regularNode' ? 'fail_open' : failPolicy,
    }
    setSaving(true)
    try {
      const ok = await onCreateClaim(claim)
      if (ok) {
        setName('')
        setMatchValue('')
        setOpen(false)
      }
    } finally {
      setSaving(false)
    }
  }

  const canSubmit =
    selectedTarget !== undefined &&
    (matchKind === 'servicePack' || matchValue.trim() !== '')

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm" disabled={targetOptions.length === 0}>
          <Plus className="h-3.5 w-3.5" />
          <span>{t.addClaimBtn}</span>
        </Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t.addClaimTitle}</DialogTitle>
          <DialogDescription>{t.addClaimDesc}</DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-3 text-xs">
          <div className="flex flex-col gap-1">
            <span className="font-medium text-foreground">
              {t.claimNameLabel}
            </span>
            <Input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t.claimNamePlaceholder}
            />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.claimMatchKindLabel}
              </span>
              <Select
                value={matchKind}
                onValueChange={(v) => {
                  setMatchKind(v as MatchKind)
                  setMatchValue('')
                }}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="domain">{t.matchKindDomain}</SelectItem>
                  <SelectItem value="process">{t.matchKindProcess}</SelectItem>
                  <SelectItem value="ip">{t.matchKindIp}</SelectItem>
                  <SelectItem value="servicePack">
                    {t.matchKindServicePack}
                  </SelectItem>
                </SelectContent>
              </Select>
            </div>

            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {matchKind === 'servicePack'
                  ? t.claimSelectPackLabel
                  : matchKind === 'process'
                    ? t.claimSelectProcessLabel
                    : t.claimMatchValueLabel}
              </span>
              {matchKind === 'servicePack' ? (
                <Select
                  value={servicePack}
                  onValueChange={(v) => setServicePack(v as ServicePackId)}
                >
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {SERVICE_PACKS.map((pack) => (
                      <SelectItem key={pack.id} value={pack.id}>
                        {pack.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : matchKind === 'process' ? (
                <ProcessPicker
                  value={matchValue}
                  onChange={setMatchValue}
                  align="right"
                />
              ) : (
                <Input
                  value={matchValue}
                  onChange={(e) => setMatchValue(e.target.value)}
                  placeholder={
                    matchKind === 'ip' ? '10.20.0.0/16' : 'api.openai.com'
                  }
                />
              )}
            </div>
          </div>

          <div className="flex flex-col gap-1">
            <span className="font-medium text-foreground">
              {t.claimTargetLabel}
            </span>
            <Select value={effectiveKey} onValueChange={handleTargetChange}>
              <SelectTrigger>
                <SelectValue placeholder={t.claimTargetPlaceholder} />
              </SelectTrigger>
              <SelectContent>
                {targetOptions.map((opt) => (
                  <SelectItem key={opt.key} value={opt.key}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          {selectedTarget?.target.kind !== 'regularNode' && (
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {t.claimFailPolicyLabel}
              </span>
              <Select
                value={failPolicy}
                onValueChange={(v) => setFailPolicy(v as FailPolicy)}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="fail_closed">
                    {t.claimFailClosedOption}
                  </SelectItem>
                  <SelectItem value="fail_open">
                    {t.claimFailOpenOption}
                  </SelectItem>
                </SelectContent>
              </Select>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <Button
              variant="outline"
              onClick={() => setOpen(false)}
              disabled={saving}
            >
              {t.cancelBtn}
            </Button>
            <Button
              disabled={!canSubmit || saving}
              onClick={() => {
                void handleSubmit()
              }}
            >
              {saving ? t.savingBtn : t.saveClaimBtn}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
