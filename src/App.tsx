import { useEffect, useState } from 'react'

import { subscribeAppEvents } from '@/api/tauri'
import { AppShell } from '@/components/layout/AppShell'
import type { NavSection } from '@/components/layout/Sidebar'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { AuditFeature } from '@/features/audit'
import { ChainWorkbenchFeature } from '@/features/chain-workbench'
import { HomeFeature } from '@/features/home'
import { RoutingFeature } from '@/features/routing'
import { SettingsFeature } from '@/features/settings'
import { SubscriptionsFeature } from '@/features/subscriptions'
import { useRoutingStore } from '@/stores/routingStore'
import { useThemeStore } from '@/stores/themeStore'

function renderSection(section: NavSection) {
  switch (section) {
    case 'home':
      return <HomeFeature />
    case 'workbench':
      return <ChainWorkbenchFeature />
    case 'routing':
      return <RoutingFeature />
    case 'subscriptions':
      return <SubscriptionsFeature />
    case 'audit':
      return <AuditFeature />
    case 'settings':
      return <SettingsFeature />
  }
}

export function App() {
  const [activeSection, setActiveSection] = useState<NavSection>('home')

  const loadState = useRoutingStore((s) => s.loadState)
  const hydrateAll = useRoutingStore((s) => s.hydrateAll)
  const refreshChain = useRoutingStore((s) => s.refreshChain)
  const refreshVerge = useRoutingStore((s) => s.refreshVerge)
  const refreshProfiles = useRoutingStore((s) => s.refreshProfiles)
  const initTheme = useThemeStore((s) => s.initTheme)

  useEffect(() => {
    const stopTheme = initTheme()
    void hydrateAll()
    let disposed = false
    let unlisten: (() => void) | undefined

    void subscribeAppEvents({
      onChainStateChanged: () => {
        void refreshChain()
      },
      onVergeChanged: () => {
        void refreshVerge()
      },
      onProfilesChanged: () => {
        void refreshProfiles()
      },
    }).then((fn) => {
      if (disposed) {
        fn()
      } else {
        unlisten = fn
      }
    })

    return () => {
      disposed = true
      stopTheme()
      unlisten?.()
    }
  }, [hydrateAll, initTheme, refreshChain, refreshProfiles, refreshVerge])

  if (loadState.status !== 'ready') {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-background p-6 text-foreground">
        <Card className="w-full max-w-md">
          <CardHeader>
            <CardTitle>Clash Chain</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-3 text-xs text-muted-foreground">
            {loadState.status === 'loading' ? (
              <span>正在初始化链式代理运行时与路由状态…</span>
            ) : (
              <>
                <span className="text-destructive">
                  初始化失败：{loadState.reason}
                </span>
                <div>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      void hydrateAll()
                    }}
                  >
                    重试连接
                  </Button>
                </div>
              </>
            )}
          </CardContent>
        </Card>
      </div>
    )
  }

  return (
    <AppShell activeSection={activeSection} onSelectSection={setActiveSection}>
      {renderSection(activeSection)}
    </AppShell>
  )
}
