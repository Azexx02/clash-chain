import type { ReactNode } from 'react'

import { GlobalAlertBanners } from '@/components/layout/GlobalAlertBanners'
import { type NavSection, Sidebar } from '@/components/layout/Sidebar'
import { ScrollArea } from '@/components/ui/scroll-area'

interface AppShellProps {
  activeSection: NavSection
  onSelectSection: (section: NavSection) => void
  children: ReactNode
}

export function AppShell({
  activeSection,
  onSelectSection,
  children,
}: AppShellProps) {
  return (
    <div className="flex h-screen w-screen overflow-hidden bg-background text-foreground">
      <Sidebar active={activeSection} onSelect={onSelectSection} />
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <GlobalAlertBanners onNavigate={onSelectSection} />
        <main className="min-h-0 flex-1 overflow-hidden">
          {activeSection === 'workbench' ? (
            <div className="h-full w-full">{children}</div>
          ) : (
            <ScrollArea className="h-full w-full">
              <div className="mx-auto max-w-6xl p-6">{children}</div>
            </ScrollArea>
          )}
        </main>
      </div>
    </div>
  )
}
