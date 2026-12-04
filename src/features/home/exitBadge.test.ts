import { describe, expect, it } from 'vitest'

import { stateBadge } from '@/features/home/exitBadge'
import { getT } from '@/locales/messages'

describe('ExitStatusCard stateBadge', () => {
  it('renders 自定义路径 for custom backup routes without primary priority edge', () => {
    const t = getT()
    const badge = stateBadge(
      { kind: 'manualRunning', active_path_obj: '_co.e1.p1', degraded: false },
      'manual_backup',
      t,
    )
    expect(badge.label).toBe('自定义路径')
    expect(badge.variant).toBe('success')
  })

  it('renders 手动优先路径 when activeOrigin is manual_primary', () => {
    const t = getT()
    const badge = stateBadge(
      { kind: 'manualRunning', active_path_obj: '_co.e1.p1', degraded: false },
      'manual_primary',
      t,
    )
    expect(badge.label).toBe('手动优先路径')
    expect(badge.variant).toBe('success')
  })

  it('renders 手动降级备选 when degraded is true', () => {
    const t = getT()
    const badge = stateBadge(
      { kind: 'manualRunning', active_path_obj: '_co.e1.p2', degraded: true },
      'manual_backup',
      t,
    )
    expect(badge.label).toBe('手动降级备选')
    expect(badge.variant).toBe('warning')
  })
})
