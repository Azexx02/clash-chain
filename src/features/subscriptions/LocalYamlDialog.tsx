import { FilePlus2 } from 'lucide-react'

import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { Input, Textarea } from '@/components/ui/input'
import { useT } from '@/locales/messages'

interface LocalYamlDialogProps {
  open: boolean
  busy: boolean
  name: string
  yaml: string
  onOpenChange: (open: boolean) => void
  onNameChange: (value: string) => void
  onYamlChange: (value: string) => void
  onCreate: () => void
}

export function LocalYamlDialog({
  open,
  busy,
  name,
  yaml,
  onOpenChange,
  onNameChange,
  onYamlChange,
  onCreate,
}: LocalYamlDialogProps) {
  const t = useT()
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogTrigger asChild>
        <Button size="sm" variant="outline">
          <FilePlus2 className="h-3.5 w-3.5" />
          <span>{t.newLocalYamlBtn}</span>
        </Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t.createLocalTitle}</DialogTitle>
          <DialogDescription>{t.createLocalDesc}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-3 text-xs">
          <Input
            value={name}
            onChange={(e) => onNameChange(e.target.value)}
            placeholder={t.localNamePlaceholder}
          />
          <Textarea
            value={yaml}
            onChange={(e) => onYamlChange(e.target.value)}
            placeholder={
              'proxies:\n  - name: "US-Static"\n    type: vless\n...'
            }
            className="min-h-48 font-mono text-xs"
          />
          <div className="flex justify-end gap-2">
            <Button
              variant="outline"
              onClick={() => onOpenChange(false)}
              disabled={busy}
            >
              {t.cancelBtn}
            </Button>
            <Button
              disabled={!name.trim() || !yaml.trim() || busy}
              onClick={onCreate}
            >
              {busy ? t.savingBtn : t.createAndParseBtn}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
