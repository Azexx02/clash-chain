import { ChevronDown, ChevronRight, RefreshCw, Sparkles } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'

import {
  type PrimaryGroupView,
  type SubscriptionSummary,
  getPrimarySubscriptionGroups,
  selectPrimaryGroupProxy,
} from '@/api/chain'
import { normalizeCommandError } from '@/api/tauri'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { useRoutingStore } from '@/stores/routingStore'

interface Mode2BPanelProps {
  primarySourceId: string
  subscriptions: SubscriptionSummary[]
  saving: boolean
  onSelectPrimarySource: (sourceId: string) => void
}

export function Mode2BPanel({
  primarySourceId,
  subscriptions,
  saving,
  onSelectPrimarySource,
}: Mode2BPanelProps) {
  const switchOutbound = useRoutingStore((s) => s.switchOutbound)
  const [expanded, setExpanded] = useState(true)
  const [groups, setGroups] = useState<PrimaryGroupView[]>([])
  const [errorMsg, setErrorMsg] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  const fetchGroups = useCallback(async () => {
    try {
      const list = await getPrimarySubscriptionGroups()
      setGroups(list)
      setErrorMsg(null)
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    }
  }, [])

  useEffect(() => {
    let active = true
    void (async () => {
      try {
        const list = await getPrimarySubscriptionGroups()
        if (active) {
          setGroups(list)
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

  const handleRefresh = async () => {
    setLoading(true)
    try {
      await fetchGroups()
    } finally {
      setLoading(false)
    }
  }

  const handleSelectMember = async (groupName: string, member: string) => {
    setErrorMsg(null)
    try {
      await selectPrimaryGroupProxy(groupName, member)
      await fetchGroups()
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    }
  }

  return (
    <div className="flex flex-col gap-4 text-xs">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="flex min-w-64 flex-1 flex-col gap-1">
          <span className="font-medium text-foreground">
            选择规则主订阅（仅继承其分组与规则，强制剥离自带 DNS）
          </span>
          <Select
            value={primarySourceId}
            disabled={saving || subscriptions.length === 0}
            onValueChange={onSelectPrimarySource}
          >
            <SelectTrigger className="h-8 text-xs">
              <SelectValue placeholder="选择一个已导入的订阅" />
            </SelectTrigger>
            <SelectContent>
              {subscriptions.map((sub) => (
                <SelectItem key={sub.sourceId} value={sub.sourceId}>
                  {sub.label} ({sub.nodes.length} 节点 / {sub.groups.length}{' '}
                  分组)
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>

        <Button
          size="sm"
          variant="outline"
          disabled={loading}
          onClick={() => {
            void handleRefresh()
          }}
        >
          <RefreshCw className="h-3.5 w-3.5" />
          <span>刷新主订阅策略组</span>
        </Button>
      </div>

      <div className="rounded-md border border-border bg-muted/30 p-3 text-muted-foreground">
        <p className="flex items-center gap-1.5 font-medium text-foreground">
          <Sparkles className="h-3.5 w-3.5 text-primary" />
          <span>编译铁律兼容保护已启用</span>
        </p>
        <p className="mt-1">
          • 自动向含 <code>include-all</code> 的测速组注入 <code>^_co\.</code>{' '}
          隔离过滤，所有固定出口自动置顶至主订阅 <code>select</code>{' '}
          分组，并合成 <code>_co.default_outbound</code> 承接末尾{' '}
          <code>MATCH</code>。
        </p>
      </div>

      {errorMsg && (
        <div className="rounded-md border border-destructive/40 bg-destructive/15 px-3 py-2 text-destructive">
          策略组读取/切换提示：{errorMsg}
        </div>
      )}

      <div className="flex flex-col gap-2">
        <button
          type="button"
          className="flex items-center justify-between rounded-md border border-border bg-card px-3 py-2 font-medium text-foreground hover:bg-accent"
          onClick={() => setExpanded((prev) => !prev)}
        >
          <span>主订阅 Select 策略组折叠面板 ({groups.length})</span>
          {expanded ? (
            <ChevronDown className="h-4 w-4 text-muted-foreground" />
          ) : (
            <ChevronRight className="h-4 w-4 text-muted-foreground" />
          )}
        </button>

        {expanded && (
          <div className="flex flex-col gap-2.5">
            {groups.length === 0 ? (
              <p className="rounded-md border border-dashed border-border p-3 text-center text-muted-foreground">
                暂无可切换的主订阅 Select
                策略组（若内核尚未启动，启动后可刷新读取实时状态）。
              </p>
            ) : (
              groups.map((group) => (
                <div
                  key={group.name}
                  className="flex flex-col gap-2 rounded-lg border border-border bg-background/60 p-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span className="font-semibold text-foreground">
                        {group.name}
                      </span>
                      <Badge variant="outline">{group.groupType}</Badge>
                      {group.now && (
                        <Badge variant="success">当前: {group.now}</Badge>
                      )}
                    </div>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        void switchOutbound({
                          kind: 'primaryGroup',
                          group_name: group.name,
                        })
                      }}
                    >
                      设为第 3 层默认兜底
                    </Button>
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {group.all.map((member) => {
                      const active = group.now === member
                      const isFixed = member.startsWith('_co.')
                      return (
                        <button
                          key={`${group.name}:${member}`}
                          type="button"
                          onClick={() => {
                            void handleSelectMember(group.name, member)
                          }}
                          className={
                            active
                              ? 'rounded-md border border-primary bg-primary/15 px-2 py-1 text-[11px] font-medium text-primary'
                              : 'rounded-md border border-border bg-card px-2 py-1 text-[11px] text-foreground hover:border-primary/50'
                          }
                        >
                          {isFixed ? `🔒 ${member}` : member}
                        </button>
                      )
                    })}
                  </div>
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  )
}
