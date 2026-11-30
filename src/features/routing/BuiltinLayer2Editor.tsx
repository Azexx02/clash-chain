import { useState } from 'react'

import type { Layer2Engine } from '@/api/chain'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'

interface BuiltinLayer2EditorProps {
  engine: Extract<Layer2Engine, { type: 'builtin' }>
  saving: boolean
  onSave: (next: Layer2Engine) => Promise<void>
}

export function BuiltinLayer2Editor({
  engine,
  saving,
  onSave,
}: BuiltinLayer2EditorProps) {
  const [cnDirect, setCnDirect] = useState(engine.cn_direct)
  const [directText, setDirectText] = useState(engine.custom_direct.join('\n'))
  const [rejectText, setRejectText] = useState(engine.custom_reject.join('\n'))

  const parseLines = (raw: string) =>
    raw
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line !== '')

  const handleSave = () => {
    void onSave({
      type: 'builtin',
      cn_direct: cnDirect,
      custom_direct: parseLines(directText),
      custom_reject: parseLines(rejectText),
    })
  }

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-4 rounded-lg border border-border px-3.5 py-2.5">
        <div>
          <p className="text-sm font-medium text-foreground">
            中国大陆 IP / 常见域名直连 (GEOSITE:CN + GEOIP:CN)
          </p>
          <p className="text-xs text-muted-foreground">
            在未命中第 1 层强锁的前提下，保证国内流量低延迟直连
          </p>
        </div>
        <Switch checked={cnDirect} onCheckedChange={setCnDirect} />
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-foreground">
            自定义直连规则 / 域名 / CIDR (每行一条)
          </span>
          <Textarea
            value={directText}
            onChange={(e) => setDirectText(e.target.value)}
            placeholder={'internal.corp\n10.0.0.0/8'}
            className="min-h-28 font-mono text-xs"
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-foreground">
            自定义阻断规则 (REJECT，每行一条)
          </span>
          <Textarea
            value={rejectText}
            onChange={(e) => setRejectText(e.target.value)}
            placeholder="ads.example.com"
            className="min-h-28 font-mono text-xs"
          />
        </div>
      </div>

      <div className="flex justify-end">
        <Button size="sm" disabled={saving} onClick={handleSave}>
          {saving ? '保存中…' : '保存第 2 层规则配置'}
        </Button>
      </div>
    </div>
  )
}
