import { Pencil } from 'lucide-react'
import { useState } from 'react'

import type { Layer2Engine } from '@/api/chain'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { CnDirectRulesDialog } from '@/features/routing/CnDirectRulesDialog'
import { useT } from '@/locales/messages'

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
  const t = useT()
  const [cnDirect, setCnDirect] = useState(engine.cn_direct)
  const [cnRulesOpen, setCnRulesOpen] = useState(false)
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
      cn_direct_rules: engine.cn_direct_rules,
      custom_direct: parseLines(directText),
      custom_reject: parseLines(rejectText),
    })
  }

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-4 rounded-lg border border-border px-3.5 py-2.5">
        <div>
          <p className="text-sm font-medium text-foreground">
            {t.cnDirectTitle}
          </p>
          <p className="text-xs text-muted-foreground">
            {t.cnDirectDesc}
            {engine.cn_direct_rules
              ? `${t.cnDirectCustomCountPrefix}${engine.cn_direct_rules.length}${t.cnDirectCustomCountSuffix}`
              : ''}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2.5">
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => setCnRulesOpen(true)}
          >
            <Pencil className="h-3 w-3" />
            <span>{t.editRulesBtn}</span>
          </Button>
          <Switch checked={cnDirect} onCheckedChange={setCnDirect} />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-foreground">
            {t.customDirectLabel}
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
            {t.customRejectLabel}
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
          {saving ? t.savingBtn : t.saveLayer2Btn}
        </Button>
      </div>

      <CnDirectRulesDialog
        open={cnRulesOpen}
        onOpenChange={setCnRulesOpen}
        rules={engine.cn_direct_rules}
        saving={saving}
        onSaveRules={(nextRules) =>
          onSave({
            type: 'builtin',
            cn_direct: cnDirect,
            cn_direct_rules: nextRules,
            custom_direct: parseLines(directText),
            custom_reject: parseLines(rejectText),
          })
        }
      />
    </div>
  )
}
