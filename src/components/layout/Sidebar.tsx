import {
  Activity,
  FolderGit2,
  GitFork,
  Home,
  Languages,
  Moon,
  Settings,
  ShieldCheck,
  Sun,
  SunMoon,
} from 'lucide-react'
import type { ComponentType } from 'react'

import appIcon from '@/assets/app-icon.png'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Separator } from '@/components/ui/scroll-area'
import { cn } from '@/lib/utils'
import { useT } from '@/locales/messages'
import { useLocaleStore } from '@/stores/localeStore'
import { useRoutingStore } from '@/stores/routingStore'
import { type ThemePreference, useThemeStore } from '@/stores/themeStore'

export type NavSection =
  | 'home'
  | 'workbench'
  | 'routing'
  | 'subscriptions'
  | 'audit'
  | 'settings'

interface NavItem {
  id: NavSection
  labelKey:
    | 'navHome'
    | 'navWorkbench'
    | 'navRouting'
    | 'navSubscriptions'
    | 'navAudit'
    | 'navSettings'
  icon: ComponentType<{ className?: string }>
}

const NAV_ITEMS: NavItem[] = [
  { id: 'home', labelKey: 'navHome', icon: Home },
  { id: 'workbench', labelKey: 'navWorkbench', icon: GitFork },
  { id: 'routing', labelKey: 'navRouting', icon: ShieldCheck },
  { id: 'subscriptions', labelKey: 'navSubscriptions', icon: FolderGit2 },
  { id: 'audit', labelKey: 'navAudit', icon: Activity },
  { id: 'settings', labelKey: 'navSettings', icon: Settings },
]

interface SidebarProps {
  active: NavSection
  onSelect: (section: NavSection) => void
}

const NEXT_THEME: Record<ThemePreference, ThemePreference> = {
  system: 'light',
  light: 'dark',
  dark: 'system',
}

export function Sidebar({ active, onSelect }: SidebarProps) {
  const t = useT()
  const locale = useLocaleStore((s) => s.locale)
  const setLocale = useLocaleStore((s) => s.setLocale)
  const verge = useRoutingStore((s) => s.verge)
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const preference = useThemeStore((s) => s.preference)
  const setPreference = useThemeStore((s) => s.setPreference)

  const sysProxyOn = verge?.enable_system_proxy === true
  const tunOn = verge?.enable_tun_mode === true
  const coreMode = runtimeState?.mode ?? 'NotRunning'

  const ThemeIcon =
    preference === 'dark' ? Moon : preference === 'light' ? Sun : SunMoon
  const themeLabel =
    preference === 'dark'
      ? t.themeDark
      : preference === 'light'
        ? t.themeLight
        : t.themeSystem

  return (
    <aside className="flex h-full w-56 shrink-0 flex-col border-r border-border bg-card">
      <div className="flex items-center justify-between px-4 py-3.5">
        <div className="flex items-center gap-2.5">
          <img
            src={appIcon}
            alt="Clash Chain"
            className="h-7 w-7 shrink-0 rounded-md"
          />
          <div>
            <p className="text-sm font-semibold tracking-tight text-foreground">
              Clash Chain
            </p>
            <p className="text-[11px] text-muted-foreground">{t.appSubtitle}</p>
          </div>
        </div>
        <Badge variant={coreMode === 'NotRunning' ? 'warning' : 'success'}>
          {coreMode === 'NotRunning' ? t.coreNotRunning : coreMode}
        </Badge>
      </div>

      <Separator />

      <nav className="flex flex-1 flex-col gap-1 p-2.5">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon
          const selected = active === item.id
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelect(item.id)}
              className={cn(
                'flex items-center gap-2.5 rounded-md px-3 py-2 text-left text-sm font-medium transition-colors',
                selected
                  ? 'bg-primary text-primary-foreground'
                  : 'text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )}
            >
              <Icon className="h-4 w-4 shrink-0" />
              <span>{t[item.labelKey]}</span>
            </button>
          )
        })}
      </nav>

      <Separator />

      <div className="flex flex-col gap-2.5 p-3">
        <div className="flex items-center justify-between text-xs">
          <span className="text-muted-foreground">{t.sysProxy}</span>
          <Badge variant={sysProxyOn ? 'success' : 'secondary'}>
            {sysProxyOn ? 'ON' : 'OFF'}
          </Badge>
        </div>
        <div className="flex items-center justify-between text-xs">
          <span className="text-muted-foreground">{t.tunMode}</span>
          <Badge variant={tunOn ? 'success' : 'secondary'}>
            {tunOn ? 'ON' : 'OFF'}
          </Badge>
        </div>
        <div className="flex items-center gap-1.5">
          <Button
            variant="outline"
            size="sm"
            onClick={() => setPreference(NEXT_THEME[preference])}
            className="min-w-0 flex-1 justify-start"
          >
            <ThemeIcon className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">{themeLabel}</span>
          </Button>
          <Button
            variant="outline"
            size="sm"
            onClick={() => setLocale(locale === 'zh-CN' ? 'en-US' : 'zh-CN')}
            title={t.languageLabel}
          >
            <Languages className="h-3.5 w-3.5" />
          </Button>
        </div>
      </div>
    </aside>
  )
}
