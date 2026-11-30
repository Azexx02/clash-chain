import { create } from 'zustand'

export type ThemePreference = 'light' | 'dark' | 'system'

const STORAGE_KEY = 'clash-chain-theme'

function applyThemeClass(pref: ThemePreference): void {
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches
  const isDark = pref === 'dark' || (pref === 'system' && prefersDark)
  document.documentElement.classList.toggle('dark', isDark)
}

function readInitialTheme(): ThemePreference {
  const stored = window.localStorage.getItem(STORAGE_KEY)
  if (stored === 'light' || stored === 'dark' || stored === 'system') {
    return stored
  }
  return 'system'
}

interface ThemeState {
  preference: ThemePreference
  setPreference: (pref: ThemePreference) => void
  initTheme: () => () => void
}

export const useThemeStore = create<ThemeState>((set, get) => ({
  preference: readInitialTheme(),

  setPreference: (pref) => {
    window.localStorage.setItem(STORAGE_KEY, pref)
    applyThemeClass(pref)
    set({ preference: pref })
  },

  initTheme: () => {
    applyThemeClass(get().preference)
    const media = window.matchMedia('(prefers-color-scheme: dark)')
    const listener = () => {
      if (get().preference === 'system') {
        applyThemeClass('system')
      }
    }
    media.addEventListener('change', listener)
    return () => media.removeEventListener('change', listener)
  },
}))
