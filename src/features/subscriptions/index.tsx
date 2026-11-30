import {
  AlertTriangle,
  Download,
  FilePlus2,
  Package,
  RefreshCw,
  Trash2,
} from 'lucide-react'
import { useState } from 'react'

import {
  createLocalProfile,
  deleteProfileById,
  enhanceProfiles,
  importProfileFromUrl,
  updateProfileById,
} from '@/api/routing'
import { normalizeCommandError } from '@/api/tauri'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { Input, Textarea } from '@/components/ui/input'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

function formatTimestamp(ts: number | null): string {
  if (!ts) {
    return '尚未记录更新时间'
  }
  const ms = ts > 1_000_000_000_000 ? ts : ts * 1000
  return new Date(ms).toLocaleString()
}

export function SubscriptionsFeature() {
  const profiles = useRoutingStore((s) => s.profiles)
  const refreshProfiles = useRoutingStore((s) => s.refreshProfiles)
  const subscriptions = useTopologyStore((s) => s.subscriptions)

  const [urlInput, setUrlInput] = useState('')
  const [localName, setLocalName] = useState('')
  const [localYaml, setLocalYaml] = useState('')
  const [localOpen, setLocalOpen] = useState(false)
  const [busyId, setBusyId] = useState<string | null>(null)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)

  const runAction = async (key: string, fn: () => Promise<void>) => {
    setBusyId(key)
    setErrorMsg(null)
    try {
      await fn()
      await refreshProfiles()
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    } finally {
      setBusyId(null)
    }
  }

  const handleImportUrl = () => {
    const trimmed = urlInput.trim()
    if (!trimmed) {
      return
    }
    void runAction('import', async () => {
      await importProfileFromUrl(trimmed)
      setUrlInput('')
    })
  }

  const handleCreateLocal = () => {
    const name = localName.trim()
    if (!name || !localYaml.trim()) {
      return
    }
    void runAction('create-local', async () => {
      await createLocalProfile(name, localYaml)
      setLocalName('')
      setLocalYaml('')
      setLocalOpen(false)
    })
  }

  const items = profiles?.items ?? []

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            订阅与资产解析
          </h1>
          <p className="text-xs text-muted-foreground">
            在 Mode 2A
            模式下，导入订阅仅提取可用代理节点、分组胶囊与指纹，忽略原配置分流规则
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Dialog open={localOpen} onOpenChange={setLocalOpen}>
            <DialogTrigger asChild>
              <Button size="sm" variant="outline">
                <FilePlus2 className="h-3.5 w-3.5" />
                <span>新建本地 YAML</span>
              </Button>
            </DialogTrigger>
            <DialogContent>
              <DialogHeader>
                <DialogTitle>创建本地订阅 / 节点片段</DialogTitle>
                <DialogDescription>
                  粘贴 Clash YAML 配置，系统将抽取 `proxies` 与 `proxy-groups`
                  进入资产池。
                </DialogDescription>
              </DialogHeader>
              <div className="flex flex-col gap-3 text-xs">
                <Input
                  value={localName}
                  onChange={(e) => setLocalName(e.target.value)}
                  placeholder="订阅源名称（例如：自建落地节点）"
                />
                <Textarea
                  value={localYaml}
                  onChange={(e) => setLocalYaml(e.target.value)}
                  placeholder={
                    'proxies:\n  - name: "US-Static"\n    type: vless\n...'
                  }
                  className="min-h-48 font-mono text-xs"
                />
                <div className="flex justify-end gap-2">
                  <Button
                    variant="outline"
                    onClick={() => setLocalOpen(false)}
                    disabled={busyId === 'create-local'}
                  >
                    取消
                  </Button>
                  <Button
                    disabled={
                      !localName.trim() ||
                      !localYaml.trim() ||
                      busyId === 'create-local'
                    }
                    onClick={handleCreateLocal}
                  >
                    {busyId === 'create-local' ? '保存中…' : '创建并解析'}
                  </Button>
                </div>
              </div>
            </DialogContent>
          </Dialog>

          <Button
            size="sm"
            variant="outline"
            disabled={busyId !== null}
            onClick={() => {
              void runAction('enhance', async () => {
                await enhanceProfiles()
              })
            }}
          >
            <RefreshCw className="h-3.5 w-3.5" />
            <span>重编译配置</span>
          </Button>
        </div>
      </div>

      {errorMsg && (
        <div className="rounded-lg border border-destructive/40 bg-destructive/15 px-3.5 py-2 text-xs text-destructive">
          操作失败：{errorMsg}
        </div>
      )}

      <Card>
        <CardHeader>
          <CardTitle>导入远程订阅 URL</CardTitle>
          <CardDescription>
            支持多机场并行导入；节点改名后优先按特征指纹无损重绑
          </CardDescription>
        </CardHeader>
        <CardContent className="flex gap-2">
          <Input
            value={urlInput}
            onChange={(e) => setUrlInput(e.target.value)}
            placeholder="https://example.com/sub/clash.yaml"
            className="flex-1"
          />
          <Button
            disabled={!urlInput.trim() || busyId !== null}
            onClick={handleImportUrl}
          >
            <Download className="h-3.5 w-3.5" />
            <span>{busyId === 'import' ? '拉取中…' : '导入订阅'}</span>
          </Button>
        </CardContent>
      </Card>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>配置文件列表 ({items.length})</CardTitle>
            <CardDescription>已持久化在配置目录中的订阅源</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2">
            {items.length === 0 ? (
              <p className="text-xs text-muted-foreground">暂无配置文件</p>
            ) : (
              items.map((item) => {
                const uid = item.uid
                return (
                  <div
                    key={uid ?? `${item.name ?? 'item'}-${item.type ?? 't'}`}
                    className="flex items-center justify-between gap-2 rounded-lg border border-border px-3 py-2.5 text-xs"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="truncate font-medium text-foreground">
                          {item.name ?? uid}
                        </span>
                        <Badge variant="outline">
                          {item.type ?? 'unknown'}
                        </Badge>
                      </div>
                      <p className="mt-0.5 text-[11px] text-muted-foreground">
                        更新时间：{formatTimestamp(item.updated)}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      {item.type === 'remote' && (
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busyId !== null || !uid}
                          onClick={() => {
                            if (!uid) {
                              return
                            }
                            void runAction(`update:${uid}`, async () => {
                              await updateProfileById(uid)
                            })
                          }}
                        >
                          <RefreshCw className="h-3.5 w-3.5" />
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyId !== null || !uid}
                        onClick={() => {
                          if (!uid) {
                            return
                          }
                          void runAction(`delete:${uid}`, async () => {
                            await deleteProfileById(uid)
                          })
                        }}
                      >
                        <Trash2 className="h-3.5 w-3.5 text-muted-foreground hover:text-destructive" />
                      </Button>
                    </div>
                  </div>
                )
              })
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>已解析资产摘要 ({subscriptions.length})</CardTitle>
            <CardDescription>
              供工作台编排与强锁选择的实时节点与策略组胶囊
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2.5">
            {subscriptions.length === 0 ? (
              <p className="text-xs text-muted-foreground">暂无已解析资产</p>
            ) : (
              subscriptions.map((sub) => (
                <div
                  key={sub.sourceId}
                  className="rounded-lg border border-border bg-muted/30 p-3 text-xs"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5 font-medium text-foreground">
                      <Package className="h-3.5 w-3.5 text-primary" />
                      <span>{sub.label}</span>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <Badge variant="secondary">{sub.nodes.length} 节点</Badge>
                      <Badge variant="outline">{sub.groups.length} 分组</Badge>
                    </div>
                  </div>
                  {sub.warnings.length > 0 && (
                    <div className="mt-2 flex flex-col gap-1 text-[11px] text-warning-foreground dark:text-warning">
                      {sub.warnings.map((warn) => (
                        <div key={warn} className="flex items-center gap-1">
                          <AlertTriangle className="h-3 w-3 shrink-0" />
                          <span>{warn}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              ))
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
