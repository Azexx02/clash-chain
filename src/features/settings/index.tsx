import { Activity, MonitorCog, Palette, Shield } from 'lucide-react'

import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import { ProbeBudgetSettings } from '@/features/settings/ProbeBudgetSettings'
import { useRoutingStore } from '@/stores/routingStore'
import { type ThemePreference, useThemeStore } from '@/stores/themeStore'

const THEME_OPTIONS: Array<{ value: ThemePreference; label: string }> = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色极简' },
  { value: 'dark', label: '深色护眼' },
]

export function SettingsFeature() {
  const probe = useRoutingStore((s) => s.probe)
  const probePort = useRoutingStore((s) => s.probePort)
  const budget = useRoutingStore((s) => s.budget)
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
          管理本机入口接管、纯净 DNS 约束、Guard/Ranker 预算策略与界面主题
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
              禁用 Fake-IP 与第三方订阅 DNS 注入，消除虚 IP 对审计的干扰
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2 text-xs text-muted-foreground">
            <p className="text-foreground">
              当前状态：
              <strong className="text-success">
                redir-host（已禁用 Fake-IP）+ 独立干净 DoH
              </strong>
            </p>
            <p>
              • 所有 Mode 2A / Mode 2B 配置均强制丢弃第三方订阅自带{' '}
              <code>dns:</code> 段，避免跨域泄漏。
            </p>
            <p>
              • 自动配置 <code>proxy-server-nameserver</code> 与{' '}
              <code>direct-nameserver</code>
              ，杜绝中继节点解析死锁并保证连接审计显示真实目标 IP。
            </p>
          </CardContent>
        </Card>
      </div>

      {probe && (
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Activity className="h-4 w-4 text-primary" />
              <span>Guard 守护、Ranker 剪枝与日预算设置</span>
            </CardTitle>
            <CardDescription>
              端到端吞吐测速、2 跳绕路剪枝阈值及两级每日流量硬顶控制
            </CardDescription>
          </CardHeader>
          <CardContent>
            <ProbeBudgetSettings
              key={JSON.stringify(probe)}
              probe={probe}
              probePort={probePort}
              budget={budget}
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
