import { Loader2, X } from 'lucide-react'

import type { DeepLinkImportEvent } from '@/api/routing'
import { Button } from '@/components/ui/button'
import { useT } from '@/locales/messages'

interface DeepLinkImportBannerProps {
  event: DeepLinkImportEvent
  onDismiss: () => void
}

export function DeepLinkImportBanner({
  event,
  onDismiss,
}: DeepLinkImportBannerProps) {
  const t = useT()
  const toneClass =
    event.status === 'failed'
      ? 'border-destructive/40 bg-destructive/15 text-destructive'
      : event.status === 'succeeded'
        ? 'border-success/30 bg-success/15 text-success'
        : 'border-primary/30 bg-primary/10 text-primary'

  const message =
    event.status === 'importing'
      ? t.deepLinkImportingTip
      : event.status === 'succeeded'
        ? `${t.deepLinkImportedTip}${event.name ?? event.uid ?? ''}`
        : `${t.deepLinkImportFailedPrefix}${event.error ?? ''}`

  return (
    <div
      className={`flex items-center justify-between gap-2 rounded-lg border px-3.5 py-2 text-xs ${toneClass}`}
    >
      <span className="flex items-center gap-2">
        {event.status === 'importing' && (
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
        )}
        <span>{message}</span>
      </span>
      {event.status !== 'importing' && (
        <Button
          size="icon"
          variant="ghost"
          className="h-6 w-6"
          aria-label={t.dismissNoticeBtn}
          onClick={onDismiss}
        >
          <X className="h-3.5 w-3.5" />
        </Button>
      )}
    </div>
  )
}
