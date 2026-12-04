import type { RunStateView } from '@/api/routing'

export type ServiceRemedy = 'install' | 'repair' | 'reinstall'

export type TunAvailability =
  | 'ready'
  | 'switching'
  | 'needSwitch'
  | 'needService'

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

export function getTunAvailability(
  state: RunStateView | null,
  serviceBusy: boolean,
): TunAvailability {
  if (serviceBusy || state?.opInFlight) {
    return 'switching'
  }
  if (!state || !state.tunCapable) {
    return 'needService'
  }
  if (state.isAdmin || state.mode === 'Service') {
    return 'ready'
  }
  return 'needSwitch'
}

export function canToggleTun(
  state: RunStateView | null,
  busy: boolean,
  currentEnabled: boolean,
): boolean {
  if (busy || state?.opInFlight) {
    return false
  }
  if (currentEnabled) {
    return true
  }
  return getTunAvailability(state, false) === 'ready'
}

export function getTunStatusKey(availability: TunAvailability) {
  switch (availability) {
    case 'ready':
      return 'settingsTunReady' as const
    case 'switching':
      return 'settingsTunSwitching' as const
    case 'needSwitch':
      return 'settingsTunNeedSwitch' as const
    case 'needService':
      return 'settingsTunNeedAdmin' as const
  }
}

export function getTunHomeDescKey(availability: TunAvailability) {
  switch (availability) {
    case 'ready':
      return 'tunReadyDesc' as const
    case 'switching':
      return 'tunSwitchingDesc' as const
    case 'needSwitch':
      return 'tunNeedSwitchDesc' as const
    case 'needService':
      return 'tunNeedAdminDesc' as const
  }
}
