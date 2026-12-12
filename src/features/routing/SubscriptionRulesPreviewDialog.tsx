import { useEffect, useState } from 'react'

import {
  type SubscriptionRulesPreview,
  previewSubscriptionExtractedRules,
} from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { ScrollArea } from '@/components/ui/scroll-area'
import { useT } from '@/locales/messages'

type FilterKind =
  | 'all'
  | 'direct'
  | 'reject'
  | 'specializedGroup'
  | 'sourceNode'
  | 'genericMainGroup'

interface SubscriptionRulesPreviewDialogProps {
  sourceId: string | null
  label: string
  onOpenChange: (open: boolean) => void
}

export function SubscriptionRulesPreviewDialog({
  sourceId,
  label,
  onOpenChange,
}: SubscriptionRulesPreviewDialogProps) {
  const t = useT()
  const [filter, setFilter] = useState<FilterKind>('all')
  const [result, setResult] = useState<{
    sourceId: string
    preview: SubscriptionRulesPreview | null
    error: string | null
  } | null>(null)

  useEffect(() => {
    if (!sourceId) {
      return
    }
    let cancelled = false
    void previewSubscriptionExtractedRules(sourceId, 200)
      .then((res) => {
        if (!cancelled) {
          setResult({ sourceId, preview: res, error: null })
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setResult({
            sourceId,
            preview: null,
            error: err instanceof Error ? err.message : String(err),
          })
        }
      })
    return () => {
      cancelled = true
    }
  }, [sourceId])

  const loading = Boolean(sourceId && result?.sourceId !== sourceId)
  const preview =
    sourceId && result?.sourceId === sourceId ? result.preview : null
  const error = sourceId && result?.sourceId === sourceId ? result.error : null

  const filteredItems =
    preview?.items.filter((item) =>
      filter === 'all' ? true : item.bucket.kind === filter,
    ) ?? []

  const seenCounts = new Map<string, number>()
  const keyedItems = filteredItems.map((item) => {
    const baseKey = `${item.ruleType}:${item.payload}:${item.rawTarget}`
    const n = (seenCounts.get(baseKey) ?? 0) + 1
    seenCounts.set(baseKey, n)
    return { item, key: n === 1 ? baseKey : `${baseKey}#${n}` }
  })

  const filterTabs: Array<{ kind: FilterKind; label: string }> = [
    { kind: 'all', label: t.subRulesPreviewAll },
    { kind: 'reject', label: t.subRulesPreviewReject },
    { kind: 'direct', label: t.subRulesPreviewDirect },
    { kind: 'specializedGroup', label: t.subRulesPreviewSpecialized },
    { kind: 'sourceNode', label: t.subRulesPreviewSourceNode },
    { kind: 'genericMainGroup', label: t.subRulesPreviewGeneric },
  ]

  return (
    <Dialog open={sourceId !== null} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle className="text-sm">
            {label}
            {t.subRulesPreviewTitleSuffix}
          </DialogTitle>
          <DialogDescription>
            {preview?.truncated ? t.subRulesPreviewTruncated : t.subRulesDesc}
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-wrap gap-1.5">
          {filterTabs.map((tab) => (
            <Button
              key={tab.kind}
              type="button"
              size="sm"
              variant={filter === tab.kind ? 'default' : 'outline'}
              onClick={() => setFilter(tab.kind)}
            >
              {tab.label}
            </Button>
          ))}
        </div>

        <ScrollArea className="h-72 rounded-md border border-border p-2.5">
          {loading ? (
            <p className="py-10 text-center text-xs text-muted-foreground">
              {t.subRulesPreviewLoading}
            </p>
          ) : error ? (
            <p className="py-10 text-center text-xs text-destructive">
              {error}
            </p>
          ) : keyedItems.length === 0 ? (
            <p className="py-10 text-center text-xs text-muted-foreground">
              {t.subRulesPreviewEmpty}
            </p>
          ) : (
            <div className="flex flex-col gap-1.5 font-mono text-xs">
              {keyedItems.map(({ item, key }) => (
                <div
                  key={key}
                  className="flex items-center justify-between gap-2 rounded border border-border/60 bg-background/60 px-2.5 py-1"
                >
                  <span className="truncate text-foreground">
                    {item.ruleType},{item.payload}
                    {item.noResolve ? ',no-resolve' : ''}
                  </span>
                  <Badge
                    variant="outline"
                    className="shrink-0 font-sans text-[10px]"
                  >
                    {item.rawTarget}
                  </Badge>
                </div>
              ))}
            </div>
          )}
        </ScrollArea>
      </DialogContent>
    </Dialog>
  )
}
