import { RefreshCw, Trash2 } from 'lucide-react'

import type { PrfItem_Serialize } from '@/api/bindings'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { ProfileScheduleBar } from '@/features/subscriptions/ProfileScheduleBar'
import { formatBytes } from '@/lib/utils'
import { useT } from '@/locales/messages'

interface ProfileItemCardProps {
  item: PrfItem_Serialize
  busyId: string | null
  onUpdate: (uid: string) => void
  onSaveSchedule: (
    uid: string,
    allowAutoUpdate: boolean,
    updateInterval: number | null,
  ) => void
  onDelete: (uid: string) => void
}

function formatTimestamp(ts: number | null, emptyText: string): string {
  if (!ts) {
    return emptyText
  }
  const ms = ts > 1_000_000_000_000 ? ts : ts * 1000
  return new Date(ms).toLocaleString()
}

function formatExpireDate(expire: number): string | null {
  if (!expire || expire <= 0) {
    return null
  }
  const ms = expire > 1_000_000_000_000 ? expire : expire * 1000
  return new Date(ms).toLocaleDateString()
}

function extractHost(rawUrl?: string): string | null {
  if (!rawUrl) {
    return null
  }
  try {
    return new URL(rawUrl).host || null
  } catch {
    return null
  }
}

export function ProfileItemCard({
  item,
  busyId,
  onUpdate,
  onSaveSchedule,
  onDelete,
}: ProfileItemCardProps) {
  const t = useT()
  const uid = item.uid
  const isRemote = item.type === 'remote'
  const host = isRemote ? extractHost(item.url) : null
  const extra = item.extra
  const hasTraffic = extra !== undefined && extra.total > 0
  const usedBytes = extra ? extra.upload + extra.download : 0
  const usagePct =
    hasTraffic && extra.total > 0
      ? Math.min(100, Math.round((usedBytes / extra.total) * 100))
      : 0
  const expireText = extra ? formatExpireDate(extra.expire) : null

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-border px-3 py-2.5 text-xs">
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate font-medium text-foreground">
              {item.name ?? uid}
            </span>
            <Badge variant={isRemote ? 'default' : 'secondary'}>
              {isRemote ? t.remoteSubBadge : t.localConfigBadge}
            </Badge>
            {host && (
              <span className="truncate text-[11px] text-muted-foreground">
                {host}
              </span>
            )}
          </div>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            {t.updatedAtPrefix}
            {formatTimestamp(item.updated, t.unrecordedUpdateTime)}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          {isRemote && (
            <Button
              size="sm"
              variant="ghost"
              disabled={busyId !== null || !uid}
              onClick={() => {
                if (uid) {
                  onUpdate(uid)
                }
              }}
              title={t.updateSubTip}
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${busyId === `update:${uid}` ? 'animate-spin' : ''}`}
              />
            </Button>
          )}
          <Button
            size="sm"
            variant="ghost"
            disabled={busyId !== null || !uid}
            onClick={() => {
              if (uid) {
                onDelete(uid)
              }
            }}
            title={t.deleteSubTip}
          >
            <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
          </Button>
        </div>
      </div>

      {(hasTraffic || expireText) && (
        <div className="flex flex-col gap-1 pt-0.5">
          <div className="flex items-center justify-between text-[11px] text-muted-foreground">
            <span>
              {hasTraffic
                ? `${formatBytes(usedBytes)} / ${formatBytes(extra.total)}`
                : t.trafficInfoFallback}
            </span>
            {expireText && (
              <span>
                {t.expireAtPrefix}
                {expireText}
              </span>
            )}
          </div>
          {hasTraffic && (
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
              <div
                className="h-full rounded-full bg-primary transition-all"
                style={{ width: `${usagePct}%` }}
              />
            </div>
          )}
        </div>
      )}

      {isRemote && uid && (
        <ProfileScheduleBar
          uid={uid}
          updated={item.updated}
          option={item.option}
          disabled={busyId !== null}
          onSaveSchedule={onSaveSchedule}
        />
      )}
    </div>
  )
}
