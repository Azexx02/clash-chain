import { create } from 'zustand'

import { type IpInfoView, fetchIpInfo } from '@/api/dashboard'
import { normalizeCommandError } from '@/api/tauri'

export const IP_AUTO_REFRESH_SECS = 300
const IP_REENTER_COOLDOWN_MS = 60_000

function makePartialIpInfo(ip: string): IpInfoView {
  return {
    ip,
    countryCode: '',
    country: '',
    region: '',
    city: '',
    isp: '',
    org: '',
    asn: 0,
    timezone: '',
    longitude: 0,
    latitude: 0,
  }
}

interface IpInfoState {
  info: IpInfoView | null
  isPartial: boolean
  fetchedAt: number | null
  fetchedKey: string | null
  loading: boolean
  error: string | null
  cacheByIp: Record<string, IpInfoView>
  requestSeq: number
  refreshIp: (
    outboundKey: string,
    knownExitIp: string | null,
    force?: boolean,
  ) => Promise<void>
}

export const useIpInfoStore = create<IpInfoState>((set, get) => ({
  info: null,
  isPartial: false,
  fetchedAt: null,
  fetchedKey: null,
  loading: false,
  error: null,
  cacheByIp: {},
  requestSeq: 0,

  refreshIp: async (outboundKey, knownExitIp, force = false) => {
    const state = get()
    const now = Date.now()
    if (
      !force &&
      state.fetchedKey === outboundKey &&
      state.info !== null &&
      !state.isPartial &&
      state.fetchedAt !== null &&
      now - state.fetchedAt < IP_REENTER_COOLDOWN_MS
    ) {
      return
    }
    if (!force && state.loading && state.fetchedKey === outboundKey) {
      return
    }

    const seq = state.requestSeq + 1
    let nextDisplay: IpInfoView | null = null
    let nextPartial = false

    if (state.fetchedKey === outboundKey && state.info !== null) {
      nextDisplay = state.info
      nextPartial = state.isPartial
    } else if (knownExitIp) {
      const cached = state.cacheByIp[knownExitIp]
      if (cached) {
        nextDisplay = cached
        nextPartial = false
      } else {
        nextDisplay = makePartialIpInfo(knownExitIp)
        nextPartial = true
      }
    }

    set({
      requestSeq: seq,
      info: nextDisplay,
      isPartial: nextPartial,
      loading: true,
      error: null,
    })

    try {
      const fresh = await fetchIpInfo()
      if (get().requestSeq !== seq) return
      set((prev) => ({
        info: fresh,
        isPartial: false,
        fetchedAt: Date.now(),
        fetchedKey: outboundKey,
        loading: false,
        error: null,
        cacheByIp: { ...prev.cacheByIp, [fresh.ip]: fresh },
      }))
    } catch (err) {
      if (get().requestSeq !== seq) return
      set({
        loading: false,
        error: normalizeCommandError(err),
      })
    }
  },
}))
