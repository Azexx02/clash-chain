import { create } from 'zustand'

import {
  type ExitTelemetry,
  type NodeRef,
  fetchNodeDelays,
  probeNodeDelays,
} from '@/api/chain'
import { normalizeCommandError } from '@/api/tauri'

const AUTO_PROBE_INTERVAL_MS = 5 * 60 * 1000

function nodeDelayKey(sourceId: string, fingerprint: string): string {
  return `${sourceId}:${fingerprint}`
}

function isLoopbackEntry(host: string): boolean {
  const lower = host.trim().toLowerCase()
  return (
    lower === '' ||
    lower === '127.0.0.1' ||
    lower === 'localhost' ||
    lower === '::1'
  )
}

interface TelemetryState {
  exits: Record<string, ExitTelemetry>
  nodeDelays: Record<string, number | null>
  testingKeys: Record<string, boolean>
  batchTesting: boolean
  lastAutoProbeAt: number
  probeError: string | null
  replaceTelemetry: (next: Record<string, ExitTelemetry>) => void
  hydrateNodeDelays: () => Promise<void>
  probeNodes: (nodes: NodeRef[]) => Promise<void>
  maybeAutoProbeNodes: (
    nodes: NodeRef[],
    minIntervalMs?: number,
  ) => Promise<void>
}

export const useTelemetryStore = create<TelemetryState>((set, get) => ({
  exits: {},
  nodeDelays: {},
  testingKeys: {},
  batchTesting: false,
  lastAutoProbeAt: 0,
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

  maybeAutoProbeNodes: async (
    nodes,
    minIntervalMs = AUTO_PROBE_INTERVAL_MS,
  ) => {
    if (get().batchTesting) {
      return
    }
    const seen = new Set<string>()
    const candidates: NodeRef[] = []
    for (const node of nodes) {
      if (isLoopbackEntry(node.entryDomain)) continue
      const key = nodeDelayKey(node.sourceId, node.fingerprint)
      if (!seen.has(key)) {
        seen.add(key)
        candidates.push(node)
      }
    }
    if (candidates.length === 0) {
      return
    }
    const stale = Date.now() - get().lastAutoProbeAt >= minIntervalMs
    const hasUntested = candidates.some(
      (n) =>
        get().nodeDelays[nodeDelayKey(n.sourceId, n.fingerprint)] === undefined,
    )
    if (!stale && !hasUntested) {
      return
    }
    await get().hydrateNodeDelays()
    const nextUntested = candidates.filter(
      (n) =>
        get().nodeDelays[nodeDelayKey(n.sourceId, n.fingerprint)] === undefined,
    )
    const targets = stale ? candidates : nextUntested
    if (targets.length === 0) {
      if (stale) set({ lastAutoProbeAt: Date.now() })
      return
    }
    set({ lastAutoProbeAt: Date.now() })
    await get().probeNodes(targets)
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
