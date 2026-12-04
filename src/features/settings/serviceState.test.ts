import { describe, expect, it } from 'vitest'

import type { RunStateView } from '@/api/routing'
import {
  canContinueWithSidecar,
  canToggleTun,
  getTunAvailability,
  resolveServiceRemedy,
} from '@/features/settings/serviceState'

function makeState(overrides: Partial<RunStateView> = {}): RunStateView {
  return {
    mode: 'NotRunning',
    service: 'notInstalled',
    serviceUnavailableReason: null,
    pendingAction: null,
    sidecarAllowed: false,
    isAdmin: false,
    opInFlight: false,
    serviceUsable: false,
    tunCapable: false,
    serviceNeedsAttention: false,
    ...overrides,
  }
}

describe('resolveServiceRemedy', () => {
  it('prefers install when pendingAction is install', () => {
    expect(
      resolveServiceRemedy(
        makeState({ service: 'unavailable', pendingAction: 'install' }),
      ),
    ).toBe('install')
  })

  it('returns repair when state is null or unavailable', () => {
    expect(resolveServiceRemedy(null)).toBe('repair')
    expect(resolveServiceRemedy(makeState({ service: 'unavailable' }))).toBe(
      'repair',
    )
  })

  it('returns install for notInstalled and reinstall for versionMismatch', () => {
    expect(resolveServiceRemedy(makeState({ service: 'notInstalled' }))).toBe(
      'install',
    )
    expect(
      resolveServiceRemedy(makeState({ service: 'versionMismatch' })),
    ).toBe('reinstall')
  })
})

describe('canContinueWithSidecar', () => {
  it('allows continuing from NotRunning or Sidecar when install is pending', () => {
    expect(
      canContinueWithSidecar(
        makeState({ pendingAction: 'install', mode: 'NotRunning' }),
      ),
    ).toBe(true)
    expect(
      canContinueWithSidecar(
        makeState({ pendingAction: 'install', mode: 'Sidecar' }),
      ),
    ).toBe(true)
    expect(
      canContinueWithSidecar(
        makeState({ pendingAction: 'install', mode: 'Service' }),
      ),
    ).toBe(false)
  })

  it('allows continuing only from NotRunning with absent/broken service when no pending action', () => {
    expect(
      canContinueWithSidecar(
        makeState({ service: 'notInstalled', mode: 'NotRunning' }),
      ),
    ).toBe(true)
    expect(
      canContinueWithSidecar(
        makeState({ service: 'versionMismatch', mode: 'NotRunning' }),
      ),
    ).toBe(true)
    expect(
      canContinueWithSidecar(
        makeState({ service: 'unavailable', mode: 'NotRunning' }),
      ),
    ).toBe(true)
    expect(
      canContinueWithSidecar(
        makeState({ service: 'ready', mode: 'NotRunning' }),
      ),
    ).toBe(false)
    expect(
      canContinueWithSidecar(
        makeState({
          service: 'versionMismatch',
          mode: 'NotRunning',
          sidecarAllowed: true,
        }),
      ),
    ).toBe(false)
    expect(
      canContinueWithSidecar(
        makeState({ service: 'versionMismatch', mode: 'Sidecar' }),
      ),
    ).toBe(false)
  })
})

describe('TUN availability guards', () => {
  it('returns needService when runtime state is absent or TUN incapable', () => {
    expect(getTunAvailability(null, false)).toBe('needService')
    expect(
      getTunAvailability(
        makeState({ service: 'notInstalled', tunCapable: false }),
        false,
      ),
    ).toBe('needService')
    expect(canToggleTun(null, false, false)).toBe(false)
    expect(
      canToggleTun(
        makeState({ service: 'notInstalled', tunCapable: false }),
        false,
        false,
      ),
    ).toBe(false)
  })

  it('requires switching when service is ready but core runs in Sidecar', () => {
    const state = makeState({
      service: 'ready',
      mode: 'Sidecar',
      tunCapable: true,
    })
    expect(getTunAvailability(state, false)).toBe('needSwitch')
    expect(canToggleTun(state, false, false)).toBe(false)
    expect(canToggleTun(state, false, true)).toBe(true)
  })

  it('allows toggling TUN once core settles in Service mode', () => {
    const state = makeState({
      service: 'ready',
      mode: 'Service',
      tunCapable: true,
    })
    expect(getTunAvailability(state, false)).toBe('ready')
    expect(canToggleTun(state, false, false)).toBe(true)
    expect(canToggleTun(state, false, true)).toBe(true)
  })

  it('locks TUN switching while service or config transition is in flight', () => {
    const ready = makeState({
      service: 'ready',
      mode: 'Service',
      tunCapable: true,
    })
    expect(getTunAvailability(ready, true)).toBe('switching')
    expect(canToggleTun(ready, true, false)).toBe(false)
    expect(canToggleTun(ready, true, true)).toBe(false)

    const opInFlight = makeState({
      service: 'ready',
      mode: 'Service',
      tunCapable: true,
      opInFlight: true,
    })
    expect(getTunAvailability(opInFlight, false)).toBe('switching')
    expect(canToggleTun(opInFlight, false, false)).toBe(false)
  })

  it('allows admin sidecar to toggle TUN immediately', () => {
    const adminSidecar = makeState({
      service: 'notInstalled',
      mode: 'Sidecar',
      isAdmin: true,
      tunCapable: true,
    })
    expect(getTunAvailability(adminSidecar, false)).toBe('ready')
    expect(canToggleTun(adminSidecar, false, false)).toBe(true)
  })
})
