import { Activity, MonitorCog, Palette, Shield } from 'lucide-react'
import { useState } from 'react'

import type { ProbeSettings } from '@/api/chain'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Input, Textarea } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { useRoutingStore } from '@/stores/routingStore'
import { type ThemePreference, useThemeStore } from '@/stores/themeStore'

function ProbeSettingsForm({
  probe,
  probePort,
  onSave,
}: {
  probe: ProbeSettings
  probePort: number
  onSave: (next: ProbeSettings) => Promise<boolean>
}) {
  const [enabled, setEnabled] = useState(probe.enabled)
  const [intervalText, setIntervalText] = useState(
    String(probe.guardIntervalSecs),
  )
  const [ipEchoUrl, setIpEchoUrl] = useState(probe.ipEchoUrl)
  const [targetsText, setTargetsText] = useState(probe.targets.join('\n'))
  const [saving, setSaving] = useState(false)
  const [savedFlag, setSavedFlag] = useState(false)

  const handleSave = async () => {
    const parsedSecs = Number.parseInt(intervalText, 10)
    const guardIntervalSecs =
      Number.isFinite(parsedSecs) && parsedSecs >= 10 ? parsedSecs : 60
    const targets = targetsText
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s !== '')
    setSaving(true)
    setSavedFlag(false)
    try {
      const ok = await onSave({
        ...probe,
        enabled,
        guardIntervalSecs,
        targets,
        ipEchoUrl: ipEchoUrl.trim() || probe.ipEchoUrl,
      })
      if (ok) {
        setSavedFlag(true)
      }
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-4 text-xs">
      <div className="flex items-center justify-between gap-4 rounded-lg border border-border px-3.5 py-2.5">
        <div>
          <p className="text-sm font-medium text-foreground">
            启用 Guard 守护与端到端探测
          </p>
          <p className="text-xs text-muted-foreground">
            内置专用探测监听器端口：{probePort} · 休眠与暂停出口维持 0 探测
          </p>
        </div>
        <Switch checked={enabled} onCheckedChange={setEnabled} />
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            Guard 巡检间隔（秒，最小 10s）
          </span>
          <Input
            type="number"
            min={10}
            value={intervalText}
            onChange={(e) => setIntervalText(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <span className="font-medium text-foreground">
            真实出口 IP Echo 服务地址
          </span>
          <Input
            value={ipEchoUrl}
            onChange={(e) => setIpEchoUrl(e.target.value)}
            placeholder="https://api.ipify.org"
          />
        </div>
      </div>

      <div className="flex flex-col gap-1">
        <span className="font-medium text-foreground">
          多目标连通性验证端点 (每行一个 URL)
        </span>
        <Textarea
          value={targetsText}
          onChange={(e) => setTargetsText(e.target.value)}
          className="min-h-24 font-mono text-xs"
        />
      </div>

      <div className="flex items-center justify-end gap-3">
        {savedFlag && (
          <span className="text-xs text-success">探测配置已应用</span>
        )}
        <Button
          size="sm"
          disabled={saving}
          onClick={() => {
            void handleSave()
          }}
        >
          {saving ? '保存中…' : '保存探测策略'}
        </Button>
      </div>
    </div>
  )
}

const THEME_OPTIONS: Array<{ value: ThemePreference; label: string }> = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色极简' },
  { value: 'dark', label: '深色护眼' },
]

export function SettingsFeature() {
  const probe = useRoutingStore((s) => s.probe)
  const probePort = useRoutingStore((s) => s.probePort)
  const verge = useRoutingStore((s) => s.verge)
  const clashInfo = useRoutingStore((s) => s.clashInfo)
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const saveProbe = useRoutingStore((s) => s.saveProbe)
  const patchVerge = useRoutingStore((s) => s.patchVerge)

  const theme = useThemeStore((s) => s.preference)
  const setTheme = useThemeStore((s) => s.setPreference)

  return (
    <div className="flex flex-col gap-6">
      <div>
        <h1 className="text-lg font-semibold text-foreground">设置</h1>
        <p className="text-xs text-muted-foreground">
          管理本机入口接管、纯净 DNS 约束、Guard 探测策略与界面主题
        </p>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <MonitorCog className="h-4 w-4 text-primary" />
              <span>系统入口与内核状态</span>
            </CardTitle>
            <CardDescription>
              控制本地流量接入方式与 mihomo 运行模式
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3 text-xs">
            <div className="flex items-center justify-between rounded-md border border-border px-3 py-2">
              <span>运行模式 / 混合端口</span>
              <Badge variant="outline">
                {runtimeState?.mode ?? 'Sidecar'} ·{' '}
                {clashInfo?.mixed_port ?? verge?.verge_mixed_port ?? 7897}
              </Badge>
            </div>
            <div className="flex items-center justify-between rounded-md border border-border px-3 py-2">
              <span>系统代理接管</span>
              <Switch
                checked={Boolean(verge?.enable_system_proxy)}
                onCheckedChange={(checked) => {
                  void patchVerge({ enable_system_proxy: checked })
                }}
              />
            </div>
            <div className="flex items-center justify-between rounded-md border border-border px-3 py-2">
              <span>
                虚拟网卡 TUN (
                {runtimeState?.tunCapable ? '就绪' : '需要服务/管理员权限'})
              </span>
              <Switch
                checked={Boolean(verge?.enable_tun_mode)}
                disabled={!runtimeState?.tunCapable}
                onCheckedChange={(checked) => {
                  void patchVerge({ enable_tun_mode: checked })
                }}
              />
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Shield className="h-4 w-4 text-primary" />
              <span>纯净 DNS 托管策略</span>
            </CardTitle>
            <CardDescription>
              L0 阶段禁用 Fake-IP，消除订阅 DNS 污染与虚 IP 干扰
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2 text-xs text-muted-foreground">
            <p className="text-foreground">
              当前状态：
              <strong className="text-success">
                增强直连真实 IP + 独立干净 DoH
              </strong>
            </p>
            <p>
              • 默认增强模式：仅对国内直连与规则匹配生效，禁止注入第三方订阅自带
              dns / nameserver-policy。
            </p>
            <p>
              • Fake-IP 已显式禁止，确保连接审计表与进程强锁展示真实目标 IP。
            </p>
          </CardContent>
        </Card>
      </div>

      {probe && (
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Activity className="h-4 w-4 text-primary" />
              <span>Guard 守护探测设置</span>
            </CardTitle>
            <CardDescription>
              多目标低成本探活与真实出口 IP 一致性校验策略
            </CardDescription>
          </CardHeader>
          <CardContent>
            <ProbeSettingsForm
              key={JSON.stringify(probe)}
              probe={probe}
              probePort={probePort}
              onSave={saveProbe}
            />
          </CardContent>
        </Card>
      )}

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            <Palette className="h-4 w-4 text-primary" />
            <span>外观主题</span>
          </CardTitle>
          <CardDescription>全语义化主题变量，无任何硬编码色值</CardDescription>
        </CardHeader>
        <CardContent className="flex gap-2">
          {THEME_OPTIONS.map((opt) => (
            <Button
              key={opt.value}
              size="sm"
              variant={theme === opt.value ? 'default' : 'outline'}
              onClick={() => setTheme(opt.value)}
            >
              {opt.label}
            </Button>
          ))}
        </CardContent>
      </Card>
    </div>
  )
}
