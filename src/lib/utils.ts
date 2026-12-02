import { type ClassValue, clsx } from 'clsx'
import { twMerge } from 'tailwind-merge'

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs))
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B'
  }
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  const exponent = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)),
    units.length - 1,
  )
  const scaled = bytes / 1024 ** exponent
  const unit = units[exponent] ?? 'B'
  return `${scaled.toFixed(exponent === 0 ? 0 : 1)} ${unit}`
}

const TIME_SLOT_ZH: Record<string, string> = {
  T0: 'T0 深夜',
  T1: 'T1 日间',
  T2: 'T2 午后',
  T3: 'T3 晚高峰',
}

const TIME_SLOT_EN: Record<string, string> = {
  T0: 'T0 Night',
  T1: 'T1 Day',
  T2: 'T2 Afternoon',
  T3: 'T3 Peak',
}

export function formatTimeSlotLabel(
  slot: string | null | undefined,
  locale: 'zh-CN' | 'en-US' = 'zh-CN',
): string | null {
  if (!slot) {
    return null
  }
  const map = locale === 'en-US' ? TIME_SLOT_EN : TIME_SLOT_ZH
  return map[slot] ?? slot
}
