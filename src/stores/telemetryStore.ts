import { create } from 'zustand'

import type { ExitTelemetry } from '@/api/chain'

interface TelemetryState {
  exits: Record<string, ExitTelemetry>
  replaceTelemetry: (next: Record<string, ExitTelemetry>) => void
}

export const useTelemetryStore = create<TelemetryState>((set) => ({
  exits: {},
  replaceTelemetry: (next) => set({ exits: next }),
}))

export function useExitTelemetry(exitId: string): ExitTelemetry | undefined {
  return useTelemetryStore((state) => state.exits[exitId])
}
