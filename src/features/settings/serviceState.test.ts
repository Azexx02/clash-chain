import { describe, expect, it } from 'vitest'

import type { RunStateView } from '@/api/routing'
import {
  canContinueWithSidecar,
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
