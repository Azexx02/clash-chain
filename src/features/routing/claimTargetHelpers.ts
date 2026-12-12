import type {
  ChainExit,
  ClaimTarget,
  CustomProxyGroup,
  NodeRef,
  SubscriptionSummary,
} from '@/api/chain'
import type { MessageMap } from '@/locales/messages'

export interface TargetOption {
  key: string
  label: string
  target: ClaimTarget
}

export function buildClaimTargetOptions(
  chainExits: ChainExit[],
  customGroups: CustomProxyGroup[],
  subscriptions: SubscriptionSummary[],
  excludedSet: Set<string>,
  regularNodes: NodeRef[],
  t: MessageMap,
): TargetOption[] {
  const options: TargetOption[] = chainExits.map((exit) => ({
    key: `exit:${exit.id}`,
    label: `${t.targetExitPrefix}${exit.displayName}`,
    target: { kind: 'chainExit', exit_id: exit.id },
  }))
  for (const group of customGroups) {
    options.push({
      key: `cg:${group.id}`,
      label: `${t.routingTargetCustomGroupPrefix}${group.name}`,
      target: { kind: 'customGroup', group_id: group.id },
    })
  }
  for (const sub of subscriptions) {
    const activeFps = new Set(
      sub.nodes
        .filter((n) => !excludedSet.has(`${n.sourceId}:${n.fingerprint}`))
        .map((n) => n.fingerprint),
    )
    for (const grp of sub.groups) {
      if (!grp.memberFingerprints.some((fp) => activeFps.has(fp))) continue
      options.push({
        key: `sg:${sub.sourceId}:${grp.groupName}`,
        label: `${t.routingTargetSourceGroupPrefix}${sub.label} / ${grp.groupName}`,
        target: {
          kind: 'sourceGroup',
          source_id: sub.sourceId,
          group_name: grp.groupName,
        },
      })
    }
  }
  for (const node of regularNodes) {
    options.push({
      key: `node:${node.sourceId}:${node.fingerprint}`,
      label: `${t.targetNodePrefix}${node.displayName}`,
      target: { kind: 'regularNode', node },
    })
  }
  return options
}

export function formatClaimTarget(
  target: ClaimTarget,
  chainExits: ChainExit[],
  customGroups: CustomProxyGroup[],
  subscriptions: SubscriptionSummary[],
  t: MessageMap,
): string {
  switch (target.kind) {
    case 'chainExit': {
      const found = chainExits.find((e) => e.id === target.exit_id)
      return found
        ? `${t.targetExitPrefix}${found.displayName}`
        : `${t.targetExitPrefix}${target.exit_id}`
    }
    case 'customGroup': {
      const found = customGroups.find((g) => g.id === target.group_id)
      return `${t.routingTargetCustomGroupPrefix}${found ? found.name : target.group_id}`
    }
    case 'sourceGroup': {
      const sub = subscriptions.find((s) => s.sourceId === target.source_id)
      return `${t.routingTargetSourceGroupPrefix}${sub ? sub.label : target.source_id} / ${target.group_name}`
    }
    case 'regularNode':
      return `${t.targetNodePrefix}${target.node.displayName}`
  }
}

export const DEFAULT_CN_DIRECT_RULES = [
  'GEOSITE,private,DIRECT',
  'GEOSITE,apple-cn,DIRECT',
  'GEOSITE,microsoft@cn,DIRECT',
  'GEOSITE,steam@cn,DIRECT',
  'GEOSITE,category-games@cn,DIRECT',
  'GEOSITE,cn,DIRECT',
]

export function claimTargetToRuleToken(target: ClaimTarget): string {
  switch (target.kind) {
    case 'chainExit':
      return `EXIT:${target.exit_id}`
    case 'customGroup':
      return `CG:${target.group_id}`
    case 'sourceGroup':
      return `SG:${target.source_id}/${target.group_name}`
    case 'regularNode':
      return `NODE:${target.node.sourceId}:${target.node.fingerprint}`
  }
}
