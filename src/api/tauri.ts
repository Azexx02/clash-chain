export { Channel } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import type {
  DeepLinkImportPayload,
  RunStateView_Serialize,
  ScanProgress,
} from '@/api/bindings'

interface CommandFailureShape {
  code?: string | null
  detail?: unknown
}

export function normalizeCommandError(error: unknown): string {
  if (typeof error === 'string') {
    return error
  }
  if (error instanceof Error) {
    return error.message
  }
  if (typeof error === 'object' && error !== null) {
    const candidate = error as CommandFailureShape
    if (typeof candidate.detail === 'string') {
      return candidate.code
        ? `[${candidate.code}] ${candidate.detail}`
        : candidate.detail
    }
  }
  return '未知IPC调用错误'
}

export async function invokeSafe<T>(call: () => Promise<T>): Promise<T> {
  try {
    return await call()
  } catch (error) {
    throw new Error(normalizeCommandError(error), { cause: error })
  }
}

export interface AppEventHandlers {
  onChainStateChanged: () => void
  onVergeChanged: () => void
  onProfilesChanged: () => void
  onRunStateChanged: (state: RunStateView_Serialize) => void
  onDeepLinkImport: (event: DeepLinkImportPayload) => void
}

export async function subscribeAppEvents(
  handlers: AppEventHandlers,
): Promise<() => void> {
  const unlisteners: UnlistenFn[] = await Promise.all([
    listen('chain://state-changed', () => {
      handlers.onChainStateChanged()
    }),
    listen('verge://refresh-verge-config', () => {
      handlers.onVergeChanged()
    }),
    listen('verge://refresh-profiles', () => {
      handlers.onProfilesChanged()
    }),
    listen('profile-changed', () => {
      handlers.onProfilesChanged()
    }),
    listen('verge://timer-updated', () => {
      handlers.onProfilesChanged()
    }),
    listen('profile-update-completed', () => {
      handlers.onProfilesChanged()
    }),
    listen<RunStateView_Serialize>('verge://run-state-changed', (event) => {
      handlers.onRunStateChanged(event.payload)
    }),
    listen<DeepLinkImportPayload>('chain://deep-link-import', (event) => {
      handlers.onDeepLinkImport(event.payload)
    }),
  ])

  return () => {
    for (const unlisten of unlisteners) {
      unlisten()
    }
  }
}

export function subscribeScanProgress(
  handler: (progress: ScanProgress) => void,
): Promise<() => void> {
  return listen<ScanProgress>('chain://scan-progress', (event) => {
    handler(event.payload)
  })
}
