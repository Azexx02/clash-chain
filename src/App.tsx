import { useEffect, useState } from 'react'

import {
  type DeepLinkImportEvent,
  takeDeepLinkImportEvent,
} from '@/api/routing'
import { subscribeAppEvents } from '@/api/tauri'
import { AppContextMenu } from '@/components/layout/AppContextMenu'
import { AppShell } from '@/components/layout/AppShell'
import { ServiceAttentionDialog } from '@/components/layout/ServiceAttentionDialog'
import type { NavSection } from '@/components/layout/Sidebar'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { AuditFeature } from '@/features/audit'
import { ChainWorkbenchFeature } from '@/features/chain-workbench'
import { HomeFeature } from '@/features/home'
import { RoutingFeature } from '@/features/routing'
import { SettingsFeature } from '@/features/settings'
import { SubscriptionsFeature } from '@/features/subscriptions'
import { useT } from '@/locales/messages'
import { useLocaleStore } from '@/stores/localeStore'
import { useRoutingStore } from '@/stores/routingStore'
import { useServiceStore } from '@/stores/serviceStore'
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
  const t = useT()
  const [activeSection, setActiveSection] = useState<NavSection>('home')

  const loadState = useRoutingStore((s) => s.loadState)
  const hydrateAll = useRoutingStore((s) => s.hydrateAll)
  const refreshChain = useRoutingStore((s) => s.refreshChain)
  const refreshVerge = useRoutingStore((s) => s.refreshVerge)
  const refreshProfiles = useRoutingStore((s) => s.refreshProfiles)
  const refreshRuntimeState = useRoutingStore((s) => s.refreshRuntimeState)
  const setRuntimeState = useRoutingStore((s) => s.setRuntimeState)
  const receiveDeepLinkImport = useRoutingStore((s) => s.receiveDeepLinkImport)
  const checkFallbackNotice = useServiceStore((s) => s.checkFallbackNotice)
  const initTheme = useThemeStore((s) => s.initTheme)
  const initLocale = useLocaleStore((s) => s.initLocale)

  useEffect(() => {
    const stopTheme = initTheme()
    initLocale()
    void hydrateAll().then(() => checkFallbackNotice())
    let disposed = false
    let unlisten: (() => void) | undefined

    const handleDeepLinkEvent = (event: DeepLinkImportEvent) => {
      if (!receiveDeepLinkImport(event)) return
      setActiveSection('subscriptions')
      if (event.status === 'succeeded') {
        void refreshProfiles()
      }
    }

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
      onRunStateChanged: (state) => {
        setRuntimeState(state)
      },
      onDeepLinkImport: handleDeepLinkEvent,
    }).then((fn) => {
      if (disposed) {
        fn()
      } else {
        unlisten = fn
        void refreshRuntimeState().catch(() => null)
        void takeDeepLinkImportEvent()
          .then((pending) => {
            if (!disposed && pending) handleDeepLinkEvent(pending)
          })
          .catch(() => null)
      }
    })

    return () => {
      disposed = true
      stopTheme()
      unlisten?.()
    }
  }, [
    checkFallbackNotice,
    hydrateAll,
    initLocale,
    initTheme,
    receiveDeepLinkImport,
    refreshChain,
    refreshProfiles,
    refreshRuntimeState,
    refreshVerge,
    setRuntimeState,
  ])

  if (loadState.status !== 'ready') {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-background p-6 text-foreground">
        <Card className="w-full max-w-md">
          <CardHeader>
            <CardTitle>Clash Chain</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-3 text-xs text-muted-foreground">
            {loadState.status === 'loading' ? (
              <span>{t.appInitLoading}</span>
            ) : (
              <>
                <span className="text-destructive">
                  {t.appInitFailed}
                  {loadState.reason}
                </span>
                <div>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      void hydrateAll()
                    }}
                  >
                    {t.appRetryConnect}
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
    <>
      <AppContextMenu />
      <ServiceAttentionDialog />
      <AppShell
        activeSection={activeSection}
        onSelectSection={setActiveSection}
      >
        {renderSection(activeSection)}
      </AppShell>
    </>
  )
}
