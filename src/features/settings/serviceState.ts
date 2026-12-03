import type { RunStateView } from '@/api/routing'

export type ServiceRemedy = 'install' | 'repair' | 'reinstall'

export function resolveServiceRemedy(
  state: RunStateView | null,
): ServiceRemedy {
  if (state?.pendingAction === 'install') {
    return 'install'
  }
  if (!state || state.service === 'unavailable') {
    return 'repair'
  }
  if (state.service === 'notInstalled') {
    return 'install'
  }
  return 'reinstall'
}

export function canContinueWithSidecar(state: RunStateView | null): boolean {
  if (!state) {
    return false
  }
  if (state.pendingAction === 'install') {
    return state.mode === 'NotRunning' || state.mode === 'Sidecar'
  }
  return (
    state.pendingAction === null &&
    !state.sidecarAllowed &&
    state.mode === 'NotRunning' &&
    (state.service === 'notInstalled' ||
      state.service === 'versionMismatch' ||
      state.service === 'unavailable')
  )
}
