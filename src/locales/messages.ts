import { EN_CORE } from '@/locales/enCore'
import { EN_DASHBOARD } from '@/locales/enDashboard'
import { EN_GROUPS } from '@/locales/enGroups'
import { EN_ROUTING_EXT } from '@/locales/enRoutingExt'
import { EN_WORKBENCH } from '@/locales/enWorkbench'
import { ZH_CORE } from '@/locales/zhCore'
import { ZH_DASHBOARD } from '@/locales/zhDashboard'
import { ZH_GROUPS } from '@/locales/zhGroups'
import { ZH_ROUTING_EXT } from '@/locales/zhRoutingExt'
import { ZH_WORKBENCH } from '@/locales/zhWorkbench'
import { useLocaleStore } from '@/stores/localeStore'

const ZH_MESSAGES = {
  ...ZH_CORE,
  ...ZH_DASHBOARD,
  ...ZH_WORKBENCH,
  ...ZH_GROUPS,
  ...ZH_ROUTING_EXT,
} as const
const EN_MESSAGES: { [K in keyof typeof ZH_MESSAGES]: string } = {
  ...EN_CORE,
  ...EN_DASHBOARD,
  ...EN_WORKBENCH,
  ...EN_GROUPS,
  ...EN_ROUTING_EXT,
}

export type MessageMap = { [K in keyof typeof ZH_MESSAGES]: string }

export function useT(): MessageMap {
  const locale = useLocaleStore((s) => s.locale)
  return locale === 'en-US' ? EN_MESSAGES : ZH_MESSAGES
}

export function getT(): MessageMap {
  return useLocaleStore.getState().locale === 'en-US'
    ? EN_MESSAGES
    : ZH_MESSAGES
}
