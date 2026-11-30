import { Plus } from 'lucide-react'
import { useState } from 'react'

import type {
  ChainExit,
  ClaimMatch,
  ClaimTarget,
  FailPolicy,
  Layer1Claim,
  NodeRef,
  ServicePackId,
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
  regularNodes: NodeRef[]
  onCreateClaim: (claim: Layer1Claim) => Promise<boolean>
}

interface TargetOption {
  key: string
  label: string
  target: ClaimTarget
}

function buildTargetOptions(
  chainExits: ChainExit[],
  regularNodes: NodeRef[],
): TargetOption[] {
  const options: TargetOption[] = chainExits.map((exit) => ({
    key: `exit:${exit.id}`,
    label: `固定出口 · ${exit.displayName}`,
    target: { kind: 'chainExit', exit_id: exit.id },
  }))
  for (const node of regularNodes) {
    options.push({
      key: `node:${node.sourceId}:${node.fingerprint}`,
      label: `普通节点 · ${node.displayName}`,
      target: { kind: 'regularNode', node },
    })
  }
  return options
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
  regularNodes,
  onCreateClaim,
}: ClaimFormDialogProps) {
  const [open, setOpen] = useState(false)
  const targetOptions = buildTargetOptions(chainExits, regularNodes)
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
        ? `服务包 ${servicePack}`
        : `${matchKind}:${matchValue.trim()}`)
    const claim: Layer1Claim = {
      id: `claim_${Date.now().toString(36)}`,
      name: label,
      enabled: true,
      matchRule,
      target: selectedTarget.target,
      failPolicy:
        selectedTarget.target.kind === 'chainExit' ? failPolicy : 'fail_open',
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
          <span>新增第 1 层强锁</span>
        </Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>新增第 1 层强锁声明</DialogTitle>
          <DialogDescription>
            声明优先级最高，将在通用分流规则与内置引擎之前精确匹配并锁定出站。
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-3 text-xs">
          <div className="flex flex-col gap-1">
            <span className="font-medium text-foreground">规则名称</span>
            <Input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="例如：公司开发环境 Claude 强锁"
            />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">匹配维度</span>
              <Select
                value={matchKind}
                onValueChange={(v) => setMatchKind(v as MatchKind)}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="domain">域名 / 后缀</SelectItem>
                  <SelectItem value="process">本地进程名</SelectItem>
                  <SelectItem value="ip">IP / CIDR</SelectItem>
                  <SelectItem value="servicePack">预设服务包</SelectItem>
                </SelectContent>
              </Select>
            </div>

            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                {matchKind === 'servicePack' ? '选择服务包' : '匹配值'}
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
              ) : (
                <Input
                  value={matchValue}
                  onChange={(e) => setMatchValue(e.target.value)}
                  placeholder={
                    matchKind === 'process'
                      ? 'codex.exe / curl'
                      : matchKind === 'ip'
                        ? '10.20.0.0/16'
                        : 'api.openai.com'
                  }
                />
              )}
            </div>
          </div>

          <div className="flex flex-col gap-1">
            <span className="font-medium text-foreground">目标出站</span>
            <Select value={effectiveKey} onValueChange={handleTargetChange}>
              <SelectTrigger>
                <SelectValue placeholder="选择一个固定出口或节点" />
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

          {selectedTarget?.target.kind === 'chainExit' && (
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">故障策略</span>
              <Select
                value={failPolicy}
                onValueChange={(v) => setFailPolicy(v as FailPolicy)}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="fail_closed">
                    Fail-Closed · 链路不可用时直接 REJECT 防泄漏
                  </SelectItem>
                  <SelectItem value="fail_open">
                    Fail-Open · 故障时允许继续向下游回落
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
              取消
            </Button>
            <Button
              disabled={!canSubmit || saving}
              onClick={() => {
                void handleSubmit()
              }}
            >
              {saving ? '保存中…' : '保存声明'}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
