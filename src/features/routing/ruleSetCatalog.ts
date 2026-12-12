import type {
  RoutineRuleTarget,
  RuleSetBehavior,
  RuleSetConfig,
  RuleSetFormat,
} from '@/api/chain'
import type { MessageMap } from '@/locales/messages'

export interface CuratedRuleSetEntry {
  id: string
  nameKey: keyof MessageMap
  url: string
  behavior: RuleSetBehavior
  format: RuleSetFormat
  defaultTarget: RoutineRuleTarget
}

const META_GEO =
  'https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo'

export const CURATED_RULE_SETS: CuratedRuleSetEntry[] = [
  {
    id: 'cat_ads',
    nameKey: 'catalogAdsReject',
    url: `${META_GEO}/geosite/category-ads-all.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'reject' },
  },
  {
    id: 'cat_private',
    nameKey: 'catalogPrivateDirect',
    url: `${META_GEO}/geosite/private.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'direct' },
  },
  {
    id: 'cat_cn_domain',
    nameKey: 'catalogCnDirect',
    url: `${META_GEO}/geosite/cn.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'direct' },
  },
  {
    id: 'cat_apple_cn',
    nameKey: 'catalogAppleCnDirect',
    url: `${META_GEO}/geosite/apple-cn.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'direct' },
  },
  {
    id: 'cat_ms_cn',
    nameKey: 'catalogMicrosoftCnDirect',
    url: `${META_GEO}/geosite/microsoft@cn.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'direct' },
  },
  {
    id: 'cat_games_cn',
    nameKey: 'catalogGamesCnDirect',
    url: `${META_GEO}/geosite/category-games@cn.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'direct' },
  },
  {
    id: 'cat_youtube',
    nameKey: 'catalogYoutube',
    url: `${META_GEO}/geosite/youtube.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'defaultOutbound' },
  },
  {
    id: 'cat_netflix',
    nameKey: 'catalogNetflix',
    url: `${META_GEO}/geosite/netflix.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'defaultOutbound' },
  },
  {
    id: 'cat_telegram_domain',
    nameKey: 'catalogTelegramDomain',
    url: `${META_GEO}/geosite/telegram.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'defaultOutbound' },
  },
  {
    id: 'cat_telegram_ip',
    nameKey: 'catalogTelegramIp',
    url: `${META_GEO}/geoip/telegram.mrs`,
    behavior: 'ipcidr',
    format: 'mrs',
    defaultTarget: { kind: 'defaultOutbound' },
  },
  {
    id: 'cat_ai',
    nameKey: 'catalogAiServices',
    url: `${META_GEO}/geosite/category-ai-!cn.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'defaultOutbound' },
  },
  {
    id: 'cat_github',
    nameKey: 'catalogGithub',
    url: `${META_GEO}/geosite/github.mrs`,
    behavior: 'domain',
    format: 'mrs',
    defaultTarget: { kind: 'defaultOutbound' },
  },
]

export function inferRuleSetFormat(url: string): RuleSetFormat {
  const clean = url.trim().split('?')[0]?.toLowerCase() ?? ''
  if (clean.endsWith('.yaml') || clean.endsWith('.yml')) {
    return 'yaml'
  }
  if (clean.endsWith('.txt') || clean.endsWith('.list')) {
    return 'text'
  }
  return 'mrs'
}

export function buildCuratedRuleSetConfig(
  entry: CuratedRuleSetEntry,
  t: MessageMap,
): RuleSetConfig {
  return {
    id: entry.id,
    name: t[entry.nameKey],
    enabled: true,
    url: entry.url,
    behavior: entry.behavior,
    format: entry.format,
    target: entry.defaultTarget,
    interval: 86_400,
  }
}
