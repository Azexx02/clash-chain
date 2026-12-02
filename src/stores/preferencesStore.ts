import { create } from 'zustand'

export type PriorityModifierKey = 'ctrl' | 'shift' | 'alt'

const PRIORITY_MOD_STORAGE_KEY = 'clash-chain:priority-modifier'

function readStoredModifier(): PriorityModifierKey {
  try {
    const raw = localStorage.getItem(PRIORITY_MOD_STORAGE_KEY)
    if (raw === 'ctrl' || raw === 'shift' || raw === 'alt') {
      return raw
    }
  } catch {
    // Ignore storage read errors in restricted webview contexts.
  }
  return 'ctrl'
}

interface PreferencesState {
  priorityModifier: PriorityModifierKey
  setPriorityModifier: (modKey: PriorityModifierKey) => void
}

export const usePreferencesStore = create<PreferencesState>((set) => ({
  priorityModifier: readStoredModifier(),
  setPriorityModifier: (modKey) => {
    try {
      localStorage.setItem(PRIORITY_MOD_STORAGE_KEY, modKey)
    } catch {
      // Ignore storage quota errors.
    }
    set({ priorityModifier: modKey })
  },
}))

export function isModifierPressed(
  event: {
    ctrlKey: boolean
    metaKey: boolean
    shiftKey: boolean
    altKey: boolean
  },
  modifier: PriorityModifierKey,
): boolean {
  switch (modifier) {
    case 'ctrl':
      return event.ctrlKey || event.metaKey
    case 'shift':
      return event.shiftKey
    case 'alt':
      return event.altKey
  }
}

export function modifierLabel(modifier: PriorityModifierKey): string {
  switch (modifier) {
    case 'ctrl':
      return 'Ctrl'
    case 'shift':
      return 'Shift'
    case 'alt':
      return 'Alt'
  }
}
