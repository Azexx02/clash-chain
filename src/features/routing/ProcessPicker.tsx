import { ChevronDown, FolderOpen, RefreshCw } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import {
  type RunningProcessItem,
  listRunningProcesses,
  pickProcessExecutable,
} from '@/api/chain'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useT } from '@/locales/messages'

interface ProcessPickerProps {
  value: string
  onChange: (next: string) => void
  onSubmitEnter?: () => void
  align?: 'left' | 'right'
}

export function ProcessPicker({
  value,
  onChange,
  onSubmitEnter,
  align = 'left',
}: ProcessPickerProps) {
  const t = useT()
  const rootRef = useRef<HTMLDivElement>(null)
  const searchRef = useRef<HTMLInputElement>(null)

  const [open, setOpen] = useState(false)
  const [loading, setLoading] = useState(false)
  const [items, setItems] = useState<RunningProcessItem[] | null>(null)
  const [query, setQuery] = useState('')

  const fetchProcesses = async () => {
    setLoading(true)
    try {
      const list = await listRunningProcesses()
      setItems(list)
    } catch {
      setItems([])
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    if (!open) {
      return
    }
    searchRef.current?.focus()
    const onMouseDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false)
      }
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        setOpen(false)
      }
    }
    document.addEventListener('mousedown', onMouseDown)
    document.addEventListener('keydown', onKeyDown, true)
    return () => {
      document.removeEventListener('mousedown', onMouseDown)
      document.removeEventListener('keydown', onKeyDown, true)
    }
  }, [open])

  const handleToggle = () => {
    const nextOpen = !open
    setOpen(nextOpen)
    if (nextOpen) {
      setQuery('')
      if (items === null && !loading) {
        void fetchProcesses()
      }
    }
  }

  const handleBrowse = async () => {
    try {
      const picked = await pickProcessExecutable()
      if (picked) {
        onChange(picked)
        setOpen(false)
      }
    } catch {
      // Ignore canceled dialog or transient platform error.
    }
  }

  const needle = query.trim().toLowerCase()
  const filtered = (items ?? []).filter(
    (item) =>
      needle === '' ||
      item.name.toLowerCase().includes(needle) ||
      item.path.toLowerCase().includes(needle),
  )

  return (
    <div ref={rootRef} className="relative flex items-center gap-1">
      <Input
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && onSubmitEnter) {
            e.preventDefault()
            onSubmitEnter()
          }
        }}
        placeholder={t.processPickerPlaceholder}
        className="flex-1 font-mono text-xs"
      />
      <Button
        type="button"
        size="sm"
        variant="outline"
        className="h-8 shrink-0 px-2"
        onClick={handleToggle}
        title={t.claimSelectProcessLabel}
      >
        <ChevronDown className="h-3.5 w-3.5" />
      </Button>

      {open && (
        <div
          className={`absolute top-full z-50 mt-1 flex w-80 max-w-[calc(100vw-2rem)] flex-col gap-1.5 rounded-md border border-border bg-card p-2 text-xs shadow-lg ${
            align === 'right' ? 'right-0' : 'left-0'
          }`}
        >
          <div className="flex items-center gap-1">
            <Input
              ref={searchRef}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.processPickerSearchPlaceholder}
              className="h-7 flex-1 text-xs"
            />
            <Button
              type="button"
              size="sm"
              variant="ghost"
              className="h-7 w-7 shrink-0 p-0"
              disabled={loading}
              onClick={() => {
                void fetchProcesses()
              }}
              title={t.processPickerRefreshTip}
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`}
              />
            </Button>
            <Button
              type="button"
              size="sm"
              variant="outline"
              className="h-7 shrink-0 gap-1 px-2 text-xs"
              onClick={() => {
                void handleBrowse()
              }}
            >
              <FolderOpen className="h-3 w-3" />
              <span>{t.processPickerBrowseBtn}</span>
            </Button>
          </div>

          <div className="max-h-52 overflow-y-auto pr-0.5">
            {loading && items === null ? (
              <p className="py-4 text-center text-muted-foreground">
                {t.processPickerLoading}
              </p>
            ) : filtered.length === 0 ? (
              <p className="py-4 text-center text-muted-foreground">
                {t.processPickerEmpty}
              </p>
            ) : (
              filtered.map((item) => (
                <button
                  key={item.name}
                  type="button"
                  onClick={() => {
                    onChange(item.name)
                    setOpen(false)
                  }}
                  className="flex w-full flex-col items-start rounded-sm px-2 py-1.5 text-left hover:bg-accent"
                >
                  <div className="flex w-full items-center justify-between gap-2">
                    <span className="truncate font-mono text-xs font-medium text-foreground">
                      {item.name}
                    </span>
                    {item.hasActiveConnection && (
                      <span className="shrink-0 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-medium text-emerald-600 dark:text-emerald-400">
                        {t.processPickerActiveBadge}
                      </span>
                    )}
                  </div>
                  {item.path && (
                    <span
                      title={item.path}
                      className="w-full truncate text-[10px] text-muted-foreground"
                    >
                      {item.path}
                    </span>
                  )}
                </button>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  )
}
