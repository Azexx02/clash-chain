import { create } from 'zustand'

export type AppLocale = 'zh-CN' | 'en-US'

const LOCALE_STORAGE_KEY = 'clash-chain:locale'

function readStoredLocale(): AppLocale {
  try {
    const raw = localStorage.getItem(LOCALE_STORAGE_KEY)
    if (raw === 'zh-CN' || raw === 'en-US') {
      return raw
    }
  } catch {
    // Ignore storage errors.
  }
  return 'zh-CN'
}

function applyHtmlLang(locale: AppLocale) {
  if (typeof document !== 'undefined') {
    document.documentElement.lang = locale
  }
}

interface LocaleState {
  locale: AppLocale
  setLocale: (locale: AppLocale) => void
  initLocale: () => void
}

export const useLocaleStore = create<LocaleState>((set) => ({
  locale: readStoredLocale(),
  setLocale: (locale) => {
    try {
      localStorage.setItem(LOCALE_STORAGE_KEY, locale)
    } catch {
      // Ignore storage errors.
    }
    applyHtmlLang(locale)
    set({ locale })
  },
  initLocale: () => {
    applyHtmlLang(readStoredLocale())
  },
}))
