import type { ExitRuntimeState, PathOrigin } from '@/api/chain'
import type { MessageMap } from '@/locales/messages'

export function stateBadge(
  state: ExitRuntimeState | undefined,
  activeOrigin: PathOrigin | null | undefined,
  t: MessageMap,
): {
  label: string
  variant: 'success' | 'warning' | 'destructive' | 'secondary' | 'default'
} {
  if (!state) {
    return { label: t.exitStatePending, variant: 'secondary' }
  }
  switch (state.kind) {
    case 'dormant':
      return { label: t.exitStateDormant, variant: 'secondary' }
    case 'coldStart':
      return { label: t.exitStateColdStart, variant: 'default' }
    case 'autoSteady':
      return { label: t.exitStateAutoSteady, variant: 'success' }
    case 'manualRunning':
      if (state.degraded) {
        return { label: t.exitStateManualDegraded, variant: 'warning' }
      }
      return {
        label:
          activeOrigin === 'manual_primary'
            ? t.exitStateManualPrimary
            : t.exitStateManualCustom,
        variant: 'success',
      }
    case 'paused':
      return { label: t.exitStatePaused, variant: 'secondary' }
    case 'rebuilding':
      return { label: t.exitStateRebuilding, variant: 'default' }
    case 'degradedGuard':
      return { label: t.exitStateDegradedGuard, variant: 'warning' }
    case 'frozen':
      return { label: t.exitStateFrozen, variant: 'destructive' }
  }
}
