import { Info, Power } from 'lucide-react'

import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'

export function StartupSettingsCard() {
  const t = useT()
  const verge = useRoutingStore((s) => s.verge)
  const vergePatching = useRoutingStore((s) => s.vergePatching)
  const patchVerge = useRoutingStore((s) => s.patchVerge)

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Power className="h-4 w-4 text-primary" />
          <span>{t.startupTitle}</span>
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-3.5 text-xs">
        <div className="flex items-center justify-between gap-2">
          <span className="font-medium text-foreground">
            {t.startupAutoLaunch}
          </span>
          <Switch
            checked={verge?.enable_auto_launch === true}
            disabled={vergePatching}
            onCheckedChange={(checked) => {
              void patchVerge({ enable_auto_launch: checked })
            }}
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <span className="font-medium text-foreground">
              {t.startupSilentStart}
            </span>
            <span title={t.startupSilentTip} className="text-muted-foreground">
              <Info className="h-3.5 w-3.5" />
            </span>
          </div>
          <Switch
            checked={verge?.enable_silent_start === true}
            disabled={vergePatching}
            onCheckedChange={(checked) => {
              void patchVerge({ enable_silent_start: checked })
            }}
          />
        </div>
      </CardContent>
    </Card>
  )
}
