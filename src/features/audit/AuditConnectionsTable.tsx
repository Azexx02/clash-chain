import {
  createColumnHelper,
  flexRender,
  getCoreRowModel,
  useReactTable,
} from '@tanstack/react-table'
import { useVirtualizer } from '@tanstack/react-virtual'
import { Lock } from 'lucide-react'
import { useMemo, useRef } from 'react'

import type { ConnectionAuditItem } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { formatBytes } from '@/lib/utils'
import { type MessageMap, useT } from '@/locales/messages'

const columnHelper = createColumnHelper<ConnectionAuditItem>()

function layerLabel(layer: string, t: MessageMap): string {
  switch (layer) {
    case 'layer1_claim':
      return t.auditLayer1Claim
    case 'layer2_ruleset':
      return t.auditLayer2RuleSet
    case 'layer2_subscription':
      return t.auditLayer2Subscription
    case 'layer2_builtin':
      return t.auditLayer2Builtin
    case 'layer3_default':
      return t.auditLayer3Default
    case 'system_bypass':
      return t.auditLayerSystemBypass
    case 'global':
      return t.auditLayerGlobal
    case 'core_inner':
      return t.auditLayerCoreInner
    default:
      return layer
  }
}

interface AuditConnectionsTableProps {
  data: ConnectionAuditItem[]
  onQuickLock: (kind: 'process' | 'domain', value: string) => void
}

export function AuditConnectionsTable({
  data,
  onQuickLock,
}: AuditConnectionsTableProps) {
  const t = useT()
  const parentRef = useRef<HTMLDivElement>(null)

  const columns = useMemo(
    () => [
      columnHelper.accessor('host', {
        header: t.auditColProcessTarget,
        cell: (info) => {
          const item = info.row.original
          const target =
            item.host || `${item.destinationIp}:${item.destinationPort}`
          return (
            <div className="min-w-0">
              <p className="truncate font-medium text-foreground">
                {item.processSource === 'core_inner' ? (
                  <Badge
                    variant="secondary"
                    className="mr-1.5 px-1.5 py-0 text-[10px]"
                  >
                    {t.auditCoreInner}
                  </Badge>
                ) : item.processSource === 'chain_probe' ? (
                  <Badge
                    variant="secondary"
                    className="mr-1.5 px-1.5 py-0 text-[10px]"
                  >
                    {t.auditChainProbe}
                  </Badge>
                ) : item.process ? (
                  <span
                    title={item.processPath || item.process}
                    className="font-semibold"
                  >
                    {item.process} ·{' '}
                  </span>
                ) : (
                  <span className="text-muted-foreground">
                    {t.auditUnknownProcess} ·{' '}
                  </span>
                )}
                <span>{target}</span>
              </p>
              <p className="truncate text-[11px] text-muted-foreground">
                {item.inboundType ? `${item.inboundType} · ` : ''}
                {item.network.toUpperCase()} {item.destinationIp}:
                {item.destinationPort}
              </p>
            </div>
          )
        },
      }),
      columnHelper.accessor('matchedLayer', {
        header: t.auditColLayerRule,
        cell: (info) => {
          const item = info.row.original
          return (
            <div className="flex flex-col gap-0.5">
              <Badge variant="outline" className="w-fit">
                {layerLabel(item.matchedLayer, t)}
              </Badge>
              <span className="truncate text-[11px] text-muted-foreground">
                {item.rule || item.rulePayload
                  ? `${item.rule} ${item.rulePayload}`.trim()
                  : item.matchedLayer === 'core_inner'
                    ? t.auditCoreInnerNoRule
                    : '—'}
              </span>
            </div>
          )
        },
      }),
      columnHelper.accessor('outboundLabel', {
        header: t.auditColOutboundIp,
        cell: (info) => {
          const item = info.row.original
          return (
            <div className="min-w-0">
              <p className="truncate font-medium text-foreground">
                {item.outboundLabel}
              </p>
              <p className="font-mono text-[11px] text-muted-foreground">
                {item.observedExitIp ?? t.auditNoFixedIp}
              </p>
            </div>
          )
        },
      }),
      columnHelper.display({
        id: 'traffic',
        header: t.auditColTraffic,
        cell: (info) => {
          const item = info.row.original
          return (
            <span className="font-mono text-[11px] text-muted-foreground">
              ↑{formatBytes(item.upload)} / ↓{formatBytes(item.download)}
            </span>
          )
        },
      }),
      columnHelper.display({
        id: 'actions',
        header: t.auditColActions,
        cell: (info) => {
          const item = info.row.original
          return (
            <div className="flex items-center gap-1">
              {item.process && (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => onQuickLock('process', item.process)}
                >
                  <Lock className="h-3 w-3" />
                  <span>{t.auditLockProcess}</span>
                </Button>
              )}
              {item.host && (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => onQuickLock('domain', item.host)}
                >
                  <span>{t.auditLockDomain}</span>
                </Button>
              )}
            </div>
          )
        },
      }),
    ],
    [onQuickLock, t],
  )

  const table = useReactTable({
    data,
    columns,
    getCoreRowModel: getCoreRowModel(),
  })

  const { rows } = table.getRowModel()
  const rowVirtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 56,
    overscan: 10,
  })

  if (rows.length === 0) {
    return (
      <p className="rounded-md border border-dashed border-border p-6 text-center text-xs text-muted-foreground">
        {t.auditNoConnections}
      </p>
    )
  }

  return (
    <div className="overflow-hidden rounded-lg border border-border">
      <div className="grid grid-cols-5 gap-3 border-b border-border bg-muted/60 px-3 py-2 text-[11px] font-semibold text-muted-foreground">
        {table
          .getHeaderGroups()
          .map((hg) =>
            hg.headers.map((header) => (
              <div key={header.id}>
                {flexRender(
                  header.column.columnDef.header,
                  header.getContext(),
                )}
              </div>
            )),
          )}
      </div>
      <div ref={parentRef} className="h-96 overflow-auto bg-card">
        <div
          style={{
            height: `${rowVirtualizer.getTotalSize()}px`,
            position: 'relative',
            width: '100%',
          }}
        >
          {rowVirtualizer.getVirtualItems().map((virtualRow) => {
            const row = rows[virtualRow.index]
            if (!row) {
              return null
            }
            return (
              <div
                key={row.id}
                style={{
                  position: 'absolute',
                  top: 0,
                  left: 0,
                  width: '100%',
                  height: `${virtualRow.size}px`,
                  transform: `translateY(${virtualRow.start}px)`,
                }}
                className="grid grid-cols-5 items-center gap-3 border-b border-border/60 px-3 text-xs hover:bg-muted/30"
              >
                {row.getVisibleCells().map((cell) => (
                  <div key={cell.id} className="min-w-0">
                    {flexRender(cell.column.columnDef.cell, cell.getContext())}
                  </div>
                ))}
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
