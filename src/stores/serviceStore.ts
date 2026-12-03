import { create } from 'zustand'

import {
  continueWithSidecar,
  installService,
  reinstallService,
  repairService,
  restartCore,
  type ServiceFallbackNotice,
  type ServiceInstallOutcome,
  takeServiceFallbackNotice,
  uninstallService,
} from '@/api/service'
import { normalizeCommandError } from '@/api/tauri'
import type { ServiceRemedy } from '@/features/settings/serviceState'
import { getT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

export type ServiceActionKind =
  | 'install'
  | 'reinstall'
  | 'repair'
  | 'uninstall'
  | 'switchToService'
  | 'continueSidecar'

type ServiceActionSource = 'settings' | 'dialog'

type ServiceOpState =
  | { status: 'idle' }
  | {
      status: 'working'
      action: ServiceActionKind
      source: ServiceActionSource
    }
  | { status: 'done'; message: string }
  | { status: 'warning'; message: string }
  | { status: 'error'; message: string }

interface ServiceStoreState {
  opState: ServiceOpState
  fallbackNotice: ServiceFallbackNotice | null
  runServiceInstall: (
    kind: ServiceRemedy,
    source?: ServiceActionSource,
  ) => Promise<boolean>
  switchToServiceMode: () => Promise<boolean>
  runServiceUninstall: () => Promise<boolean>
  runContinueWithSidecar: (source?: ServiceActionSource) => Promise<boolean>
  checkFallbackNotice: () => Promise<void>
  dismissFeedback: () => void
  dismissFallbackNotice: () => void
}

async function syncStoresAfterServiceChange(): Promise<void> {
  const routing = useRoutingStore.getState()
  await Promise.all([
    routing.refreshVerge(),
    routing.refreshChain(),
    routing.refreshRuntimeState().catch(() => null),
  ])
}

async function invokeInstallKind(
  kind: ServiceRemedy,
): Promise<ServiceInstallOutcome> {
  switch (kind) {
    case 'install':
      return installService()
    case 'reinstall':
      return reinstallService()
    case 'repair':
      return repairService()
  }
}

export const useServiceStore = create<ServiceStoreState>((set) => ({
  opState: { status: 'idle' },
  fallbackNotice: null,

  dismissFeedback: () => set({ opState: { status: 'idle' } }),
  dismissFallbackNotice: () => set({ fallbackNotice: null }),

  checkFallbackNotice: async () => {
    try {
      const notice = await takeServiceFallbackNotice()
      if (notice !== null) {
        set({ fallbackNotice: notice })
      }
    } catch {
      // Ignore startup poll failure if backend is not ready yet.
    }
  },

  runServiceInstall: async (kind, source = 'settings') => {
    const t = getT()
    set({
      opState: { status: 'working', action: kind, source },
      fallbackNotice: null,
    })
    try {
      const outcome = await invokeInstallKind(kind)
      await useRoutingStore
        .getState()
        .refreshRuntimeState()
        .catch(() => null)

      if (outcome.status === 'sidecar') {
        await syncStoresAfterServiceChange()
        set({
          opState: {
            status: 'warning',
            message: `${t.serviceSidecarFallbackWarn}${outcome.reason}`,
          },
        })
        return true
      }

      await restartCore()
      await syncStoresAfterServiceChange()
      const notice = await takeServiceFallbackNotice().catch(() => null)
      set({
        opState: { status: 'done', message: t.serviceInstalledMsg },
        fallbackNotice: notice,
      })
      return true
    } catch (error) {
      await useRoutingStore
        .getState()
        .refreshRuntimeState()
        .catch(() => null)
      set({
        opState: { status: 'error', message: normalizeCommandError(error) },
      })
      return false
    }
  },

  switchToServiceMode: async () => {
    const t = getT()
    set({
      opState: {
        status: 'working',
        action: 'switchToService',
        source: 'settings',
      },
      fallbackNotice: null,
    })
    try {
      await restartCore()
      await syncStoresAfterServiceChange()
      const notice = await takeServiceFallbackNotice().catch(() => null)
      set({
        opState: { status: 'done', message: t.serviceSwitchedMsg },
        fallbackNotice: notice,
      })
      return true
    } catch (error) {
      await useRoutingStore
        .getState()
        .refreshRuntimeState()
        .catch(() => null)
      set({
        opState: { status: 'error', message: normalizeCommandError(error) },
      })
      return false
    }
  },

  runServiceUninstall: async () => {
    const t = getT()
    set({
      opState: { status: 'working', action: 'uninstall', source: 'settings' },
      fallbackNotice: null,
    })
    try {
      await uninstallService()
      await syncStoresAfterServiceChange()
      set({ opState: { status: 'done', message: t.serviceUninstalledMsg } })
      return true
    } catch (error) {
      await useRoutingStore
        .getState()
        .refreshRuntimeState()
        .catch(() => null)
      set({
        opState: { status: 'error', message: normalizeCommandError(error) },
      })
      return false
    }
  },

  runContinueWithSidecar: async (source = 'dialog') => {
    set({
      opState: { status: 'working', action: 'continueSidecar', source },
    })
    try {
      await continueWithSidecar()
      await syncStoresAfterServiceChange()
      set({ opState: { status: 'idle' } })
      return true
    } catch (error) {
      await useRoutingStore
        .getState()
        .refreshRuntimeState()
        .catch(() => null)
      set({
        opState: { status: 'error', message: normalizeCommandError(error) },
      })
      return false
    }
  },
}))
