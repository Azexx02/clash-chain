import { useEffect } from 'react'

import { subscribeAppEvents } from '@/api/tauri'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { useRoutingStore } from '@/stores/routingStore'
import { useThemeStore } from '@/stores/themeStore'

export function App() {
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

  return (
    <div className="flex h-screen w-screen items-center justify-center bg-background p-6 text-foreground">
      <Card className="w-full max-w-md">
        <CardHeader>
          <CardTitle>Clash Chain</CardTitle>
        </CardHeader>
        <CardContent className="text-sm text-muted-foreground">
          {loadState.status === 'loading' && '正在初始化链式代理运行时...'}
          {loadState.status === 'ready' && '前端架构与强类型 IPC 契约就绪'}
          {loadState.status === 'error' && `初始化失败：${loadState.reason}`}
        </CardContent>
      </Card>
    </div>
  )
}
