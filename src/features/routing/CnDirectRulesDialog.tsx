import { RotateCcw } from 'lucide-react'
import { useState } from 'react'

import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Textarea } from '@/components/ui/input'
import { useT } from '@/locales/messages'

const DEFAULT_CN_DIRECT_RULES = ['GEOSITE,cn,DIRECT', 'GEOIP,CN,DIRECT']

interface CnDirectRulesDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  rules: string[] | null
  saving: boolean
  onSaveRules: (next: string[] | null) => Promise<void>
}

export function CnDirectRulesDialog({
  open,
  onOpenChange,
  rules,
  saving,
  onSaveRules,
}: CnDirectRulesDialogProps) {
  const t = useT()
  const initial = (rules ?? DEFAULT_CN_DIRECT_RULES).join('\n')
  const [text, setText] = useState(initial)

  const handleOpenChange = (nextOpen: boolean) => {
    if (nextOpen) {
      setText((rules ?? DEFAULT_CN_DIRECT_RULES).join('\n'))
    }
    onOpenChange(nextOpen)
  }

  const handleReset = () => {
    setText(DEFAULT_CN_DIRECT_RULES.join('\n'))
    void onSaveRules(null).then(() => onOpenChange(false))
  }

  const handleSave = () => {
    const parsed = text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line !== '')
    void onSaveRules(parsed).then(() => onOpenChange(false))
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle className="text-sm">{t.cnRulesTitle}</DialogTitle>
          <DialogDescription>
            {t.cnRulesDescPrefix}
            <code>GEOSITE,cn,DIRECT</code>
            {t.cnRulesDescMid}
            <code>GEOIP,CN,DIRECT</code>
            {t.cnRulesDescSuffix}
          </DialogDescription>
        </DialogHeader>

        <Textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          className="min-h-40 font-mono text-xs"
          placeholder={DEFAULT_CN_DIRECT_RULES.join('\n')}
        />

        <div className="flex items-center justify-between gap-2 pt-1">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={saving}
            onClick={handleReset}
          >
            <RotateCcw className="h-3.5 w-3.5" />
            <span>{t.restoreDefaultBtn}</span>
          </Button>
          <div className="flex gap-2">
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={() => onOpenChange(false)}
            >
              {t.cancelBtn}
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={saving}
              onClick={handleSave}
            >
              {saving ? t.savingBtn : t.saveRulesBtn}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
