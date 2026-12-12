import type {
  CustomProxyGroup,
  NodeRef,
  RoutineRuleTarget,
  SubscriptionSummary,
} from '@/api/chain'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { useT } from '@/locales/messages'

interface RoutineTargetSelectProps {
  value: RoutineRuleTarget
  customGroups: CustomProxyGroup[]
  subscriptions: SubscriptionSummary[]
  regularNodes: NodeRef[]
  disabled?: boolean
  onChange: (next: RoutineRuleTarget) => void
}

function encodeTarget(target: RoutineRuleTarget): string {
  switch (target.kind) {
    case 'direct':
      return 'direct'
    case 'reject':
      return 'reject'
    case 'defaultOutbound':
      return 'default'
    case 'customGroup':
      return `cg:${target.group_id}`
    case 'sourceGroup':
      return `sg:${target.source_id}\u0000${target.group_name}`
    case 'regularNode':
      return `node:${target.node.sourceId}\u0000${target.node.fingerprint}`
  }
}

export function RoutineTargetSelect({
  value,
  customGroups,
  subscriptions,
  regularNodes,
  disabled,
  onChange,
}: RoutineTargetSelectProps) {
  const t = useT()

  const options: Array<{
    key: string
    label: string
    target: RoutineRuleTarget
  }> = [
    {
      key: 'default',
      label: t.routineTargetDefault,
      target: { kind: 'defaultOutbound' },
    },
    { key: 'direct', label: t.routineTargetDirect, target: { kind: 'direct' } },
    { key: 'reject', label: t.routineTargetReject, target: { kind: 'reject' } },
    ...customGroups.map((g) => ({
      key: `cg:${g.id}`,
      label: `${t.routineTargetCustomGroup}${g.name}`,
      target: { kind: 'customGroup', group_id: g.id } as RoutineRuleTarget,
    })),
    ...subscriptions.flatMap((sub) =>
      sub.groups.map((grp) => ({
        key: `sg:${sub.sourceId}\u0000${grp.groupName}`,
        label: `${t.routineTargetSourceGroup}${sub.label} / ${grp.groupName}`,
        target: {
          kind: 'sourceGroup',
          source_id: sub.sourceId,
          group_name: grp.groupName,
        } as RoutineRuleTarget,
      })),
    ),
    ...regularNodes.slice(0, 60).map((node) => ({
      key: `node:${node.sourceId}\u0000${node.fingerprint}`,
      label: `${t.routineTargetNode}${node.displayName}`,
      target: { kind: 'regularNode', node } as RoutineRuleTarget,
    })),
  ]

  const selectedKey = encodeTarget(value)
  const effectiveOptions = options.some((o) => o.key === selectedKey)
    ? options
    : [{ key: selectedKey, label: selectedKey, target: value }, ...options]

  return (
    <Select
      value={selectedKey}
      disabled={disabled}
      onValueChange={(nextKey) => {
        const hit = effectiveOptions.find((o) => o.key === nextKey)
        if (hit) {
          onChange(hit.target)
        }
      }}
    >
      <SelectTrigger className="h-8 w-52 text-xs">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {effectiveOptions.map((opt) => (
          <SelectItem key={opt.key} value={opt.key} className="text-xs">
            {opt.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
