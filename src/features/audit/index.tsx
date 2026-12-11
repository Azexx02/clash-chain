import { RefreshCw, Terminal } from 'lucide-react'
import { useCallback, useEffect, useMemo, useState } from 'react'

import {
  type ConnectionAuditItem,
  type Layer1Claim,
  fetchActiveConnectionsAudit,
} from '@/api/chain'
import { fetchClashLogs } from '@/api/routing'
import { normalizeCommandError } from '@/api/tauri'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { AuditConnectionsTable } from '@/features/audit/AuditConnectionsTable'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

interface LogEntry {
  seq: number
  text: string
}

export function AuditFeature() {
  const t = useT()
  const routing = useRoutingStore((s) => s.routing)
  const saveRouting = useRoutingStore((s) => s.saveRouting)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const selectedExitId = useTopologyStore((s) => s.selectedExitId)
  const subscriptions = useTopologyStore((s) => s.subscriptions)

  const [connections, setConnections] = useState<ConnectionAuditItem[]>([])
  const [logs, setLogs] = useState<LogEntry[]>([])
  const [query, setQuery] = useState('')
  const [activeTab, setActiveTab] = useState('audit')
  const [autoRefresh, setAutoRefresh] = useState(true)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)
  const [noticeMsg, setNoticeMsg] = useState<string | null>(null)
  const [refreshing, setRefreshing] = useState(false)

  const loadAll = useCallback(async () => {
    try {
      const [items, entries] = await Promise.all([
        fetchActiveConnectionsAudit(),
        fetchClashLogs(),
      ])
      setConnections(items)
      setLogs(entries.map((text, seq) => ({ seq, text })))
      setErrorMsg(null)
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    }
  }, [])

  useEffect(() => {
    if (!autoRefresh || activeTab !== 'audit') return
    const timer = window.setInterval(() => {
      if (!document.hidden) {
        void loadAll()
      }
    }, 3000)
    return () => window.clearInterval(timer)
  }, [activeTab, autoRefresh, loadAll])

  useEffect(() => {
    let active = true
    void (async () => {
      try {
        const [items, entries] = await Promise.all([
          fetchActiveConnectionsAudit(),
          fetchClashLogs(),
        ])
        if (active) {
          setConnections(items)
          setLogs(entries.map((text, seq) => ({ seq, text })))
        }
      } catch (error) {
        if (active) {
          setErrorMsg(normalizeCommandError(error))
        }
      }
    })()
    return () => {
      active = false
    }
  }, [])

  const handleManualRefresh = async () => {
    setRefreshing(true)
    try {
      await loadAll()
    } finally {
      setRefreshing(false)
    }
  }

  const quickLock = useCallback(
    async (kind: 'process' | 'domain', value: string) => {
      if (!routing || !value.trim()) {
        return
      }
      const targetExit =
        chainExits.find((e) => e.id === selectedExitId) ?? chainExits[0] ?? null
      const fallbackNode = subscriptions[0]?.nodes[0] ?? null
      if (!targetExit && !fallbackNode) {
        setErrorMsg(t.auditNoTargetError)
        return
      }
      const claim: Layer1Claim = {
        id: `claim_${Date.now().toString(36)}`,
        name: `${t.auditQuickLockName}${value.trim()}`,
        enabled: true,
        matchRule:
          kind === 'process'
            ? { type: 'process', value: value.trim() }
            : { type: 'domain', value: value.trim() },
        target: targetExit
          ? { kind: 'chainExit', exit_id: targetExit.id }
          : { kind: 'regularNode', node: fallbackNode! },
        failPolicy: targetExit ? 'fail_closed' : 'fail_open',
      }
      const ok = await saveRouting({
        ...routing,
        layer1Claims: [...routing.layer1Claims, claim],
      })
      if (ok) {
        const kindLabel = kind === 'process' ? t.matchProcess : t.matchDomain
        setNoticeMsg(
          `${t.auditQuickLockNoticePrefix}${kindLabel}${value.trim()} → ${targetExit ? targetExit.displayName : fallbackNode?.displayName}`,
        )
      }
    },
    [
      chainExits,
      routing,
      saveRouting,
      selectedExitId,
      subscriptions,
      t.auditNoTargetError,
      t.auditQuickLockName,
      t.auditQuickLockNoticePrefix,
      t.matchDomain,
      t.matchProcess,
    ],
  )

  const filtered = useMemo(() => {
    const lower = query.trim().toLowerCase()
    if (!lower) {
      return connections
    }
    return connections.filter(
      (c) =>
        c.process.toLowerCase().includes(lower) ||
        c.processPath.toLowerCase().includes(lower) ||
        c.host.toLowerCase().includes(lower) ||
        c.outboundLabel.toLowerCase().includes(lower) ||
        c.destinationIp.toLowerCase().includes(lower) ||
        c.rulePayload.toLowerCase().includes(lower),
    )
  }, [connections, query])

  const identifiedCount = useMemo(
    () => connections.filter((c) => c.process.length > 0).length,
    [connections],
  )

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            {t.auditTitle}
          </h1>
          <p className="text-xs text-muted-foreground">{t.auditSubtitle}</p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            size="sm"
            variant={autoRefresh ? 'secondary' : 'outline'}
            onClick={() => setAutoRefresh((prev) => !prev)}
          >
            {autoRefresh ? t.auditAutoRefreshOn : t.auditAutoRefreshOff}
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={refreshing}
            onClick={() => {
              void handleManualRefresh()
            }}
          >
            <RefreshCw className="h-3.5 w-3.5" />
            <span>{refreshing ? t.refreshingBtn : t.refreshDataBtn}</span>
          </Button>
        </div>
      </div>

      {errorMsg && (
        <div className="rounded-lg border border-destructive/40 bg-destructive/15 px-3.5 py-2 text-xs text-destructive">
          {t.readFailedPrefix}
          {errorMsg}
        </div>
      )}
      {noticeMsg && (
        <div className="rounded-lg border border-success/40 bg-success/15 px-3.5 py-2 text-xs text-success">
          {noticeMsg}
        </div>
      )}

      <Tabs value={activeTab} onValueChange={setActiveTab}>
        <TabsList>
          <TabsTrigger value="audit">
            {t.auditTabConnections} ({filtered.length})
          </TabsTrigger>
          <TabsTrigger value="logs">
            {t.auditTabLogs} ({logs.length})
          </TabsTrigger>
        </TabsList>

        <TabsContent value="audit">
          <Card>
            <CardHeader className="flex flex-row items-center justify-between gap-4">
              <div className="flex items-center gap-3">
                <CardTitle>{t.auditTableTitle}</CardTitle>
                <span className="text-xs text-muted-foreground">
                  {t.auditSummaryPrefix}
                  {connections.length}
                  {t.auditSummaryMid}
                  {identifiedCount}
                  {t.auditSummarySuffix}
                </span>
              </div>
              <Input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={t.auditFilterPlaceholder}
                className="h-8 w-64 text-xs"
              />
            </CardHeader>
            <CardContent>
              <AuditConnectionsTable
                data={filtered}
                onQuickLock={(kind, value) => {
                  void quickLock(kind, value)
                }}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="logs">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <Terminal className="h-4 w-4 text-primary" />
                <span>{t.auditLogsTitle}</span>
              </CardTitle>
            </CardHeader>
            <CardContent>
              <div className="h-96 overflow-auto rounded-lg border border-border bg-background p-3 font-mono text-[11px] leading-relaxed text-foreground">
                {logs.length === 0 ? (
                  <span className="text-muted-foreground">{t.auditNoLogs}</span>
                ) : (
                  logs.map((entry) => (
                    <div key={entry.seq} className="break-all">
                      {entry.text}
                    </div>
                  ))
                )}
              </div>
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>
    </div>
  )
}
