import { create } from 'zustand'

import {
  type ExitTelemetry,
  type NodeRef,
  fetchNodeDelays,
  probeNodeDelays,
} from '@/api/chain'
import { normalizeCommandError } from '@/api/tauri'

function nodeDelayKey(sourceId: string, fingerprint: string): string {
  return `${sourceId}:${fingerprint}`
}

interface TelemetryState {
  exits: Record<string, ExitTelemetry>
  nodeDelays: Record<string, number | null>
  testingKeys: Record<string, boolean>
  batchTesting: boolean
  probeError: string | null
  replaceTelemetry: (next: Record<string, ExitTelemetry>) => void
  hydrateNodeDelays: () => Promise<void>
  probeNodes: (nodes: NodeRef[]) => Promise<void>
}

export const useTelemetryStore = create<TelemetryState>((set) => ({
  exits: {},
  nodeDelays: {},
  testingKeys: {},
  batchTesting: false,
  probeError: null,

  replaceTelemetry: (next) => set({ exits: next }),

  hydrateNodeDelays: async () => {
    try {
      const delays = await fetchNodeDelays()
      set((state) => ({
        nodeDelays: { ...state.nodeDelays, ...delays },
        probeError: null,
      }))
    } catch (error) {
      set({ probeError: normalizeCommandError(error) })
    }
  },

  probeNodes: async (nodes) => {
    if (nodes.length === 0) {
      return
    }
    const keys = nodes.map((n) => nodeDelayKey(n.sourceId, n.fingerprint))
    const isBatch = keys.length > 1
    set((state) => {
      const nextTesting = { ...state.testingKeys }
      for (const key of keys) {
        nextTesting[key] = true
      }
      return {
        testingKeys: nextTesting,
        batchTesting: isBatch ? true : state.batchTesting,
        probeError: null,
      }
    })
    try {
      const results = await probeNodeDelays(nodes)
      set((state) => ({
        nodeDelays: { ...state.nodeDelays, ...results },
      }))
    } catch (error) {
      set({ probeError: normalizeCommandError(error) })
    } finally {
      set((state) => {
        const nextTesting = { ...state.testingKeys }
        for (const key of keys) {
          delete nextTesting[key]
        }
        return {
          testingKeys: nextTesting,
          batchTesting: isBatch ? false : state.batchTesting,
        }
      })
    }
  },
}))

export function useExitTelemetry(exitId: string): ExitTelemetry | undefined {
  return useTelemetryStore((state) => state.exits[exitId])
}

export function useNodeDelay(
  sourceId: string,
  fingerprint: string,
): number | null | undefined {
  const key = nodeDelayKey(sourceId, fingerprint)
  return useTelemetryStore((state) => state.nodeDelays[key])
}

export function useNodeTesting(sourceId: string, fingerprint: string): boolean {
  const key = nodeDelayKey(sourceId, fingerprint)
  return useTelemetryStore((state) => Boolean(state.testingKeys[key]))
}
