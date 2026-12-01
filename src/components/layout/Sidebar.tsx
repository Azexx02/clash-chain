import {
  Activity,
  FolderGit2,
  GitFork,
  Home,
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
  label: string
  icon: ComponentType<{ className?: string }>
}

const NAV_ITEMS: NavItem[] = [
  { id: 'home', label: '首页概览', icon: Home },
  { id: 'workbench', label: '链式工作台', icon: GitFork },
  { id: 'routing', label: '强锁与分流', icon: ShieldCheck },
  { id: 'subscriptions', label: '订阅资产池', icon: FolderGit2 },
  { id: 'audit', label: '连接与日志', icon: Activity },
  { id: 'settings', label: '系统设置', icon: Settings },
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

const THEME_LABEL: Record<ThemePreference, string> = {
  system: '跟随系统',
  light: '浅色模式',
  dark: '深色模式',
}

export function Sidebar({ active, onSelect }: SidebarProps) {
  const verge = useRoutingStore((s) => s.verge)
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const preference = useThemeStore((s) => s.preference)
  const setPreference = useThemeStore((s) => s.setPreference)

  const sysProxyOn = verge?.enable_system_proxy === true
  const tunOn = verge?.enable_tun_mode === true
  const coreMode = runtimeState?.mode ?? 'NotRunning'

  const ThemeIcon =
    preference === 'dark' ? Moon : preference === 'light' ? Sun : SunMoon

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
            <p className="text-[11px] text-muted-foreground">
              固定出口链式代理
            </p>
          </div>
        </div>
        <Badge variant={coreMode === 'NotRunning' ? 'warning' : 'success'}>
          {coreMode === 'NotRunning' ? '内核未启动' : coreMode}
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
              <span>{item.label}</span>
            </button>
          )
        })}
      </nav>

      <Separator />

      <div className="flex flex-col gap-2.5 p-3">
        <div className="flex items-center justify-between text-xs">
          <span className="text-muted-foreground">系统代理</span>
          <Badge variant={sysProxyOn ? 'success' : 'secondary'}>
            {sysProxyOn ? '已开启' : '关闭'}
          </Badge>
        </div>
        <div className="flex items-center justify-between text-xs">
          <span className="text-muted-foreground">TUN 接管</span>
          <Badge variant={tunOn ? 'success' : 'secondary'}>
            {tunOn ? '已开启' : '关闭'}
          </Badge>
        </div>
        <Button
          variant="outline"
          size="sm"
          onClick={() => setPreference(NEXT_THEME[preference])}
          className="w-full justify-start"
        >
          <ThemeIcon className="h-3.5 w-3.5" />
          <span>主题：{THEME_LABEL[preference]}</span>
        </Button>
      </div>
    </aside>
  )
}
