import { AlertTriangle, Loader2 } from 'lucide-react'

import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  canContinueWithSidecar,
  resolveServiceRemedy,
  type ServiceRemedy,
} from '@/features/settings/serviceState'
import { type MessageMap, useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useServiceStore } from '@/stores/serviceStore'

function remedyButtonLabel(remedy: ServiceRemedy, t: MessageMap): string {
  switch (remedy) {
    case 'install':
      return t.serviceInstallBtn
    case 'reinstall':
      return t.serviceReinstallBtn
    case 'repair':
      return t.serviceRepairBtn
  }
}

function remedyDescription(remedy: ServiceRemedy, t: MessageMap): string {
  switch (remedy) {
    case 'install':
      return t.serviceDialogDescInstall
    case 'reinstall':
      return t.serviceDialogDescReinstall
    case 'repair':
      return t.serviceDialogDescRepair
  }
}

export function ServiceAttentionDialog() {
  const t = useT()
  const runtimeState = useRoutingStore((s) => s.runtimeState)
  const opState = useServiceStore((s) => s.opState)
  const runServiceInstall = useServiceStore((s) => s.runServiceInstall)
  const runContinueWithSidecar = useServiceStore(
    (s) => s.runContinueWithSidecar,
  )

  const needsAttention = Boolean(runtimeState?.serviceNeedsAttention)
  const working = opState.status === 'working'
  const open =
    needsAttention ||
    (opState.status === 'working' && opState.source === 'dialog')
  if (!open) {
    return null
  }

  const remedy = resolveServiceRemedy(runtimeState)
  const checking =
    working ||
    !runtimeState ||
    runtimeState.opInFlight ||
    runtimeState.service === 'unknown'
  const canContinue = !checking && canContinueWithSidecar(runtimeState)

  return (
    <Dialog open={open} onOpenChange={() => {}}>
      <DialogContent
        className="max-w-md [&>button]:hidden"
        onEscapeKeyDown={(e) => e.preventDefault()}
        onPointerDownOutside={(e) => e.preventDefault()}
        onInteractOutside={(e) => e.preventDefault()}
      >
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <AlertTriangle className="h-4 w-4 text-warning" />
            <span>{t.serviceDialogTitle}</span>
          </DialogTitle>
          <DialogDescription>
            {checking ? t.serviceHealthUnknown : remedyDescription(remedy, t)}
          </DialogDescription>
        </DialogHeader>

        {runtimeState?.serviceUnavailableReason && (
          <div className="rounded-md border border-border bg-muted/40 px-3 py-2 text-xs text-muted-foreground break-all">
            {runtimeState.serviceUnavailableReason}
          </div>
        )}

        {opState.status === 'error' && (
          <div className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive break-all">
            {opState.message}
          </div>
        )}

        <div className="flex items-center justify-end gap-2 pt-1">
          <Button
            variant="outline"
            size="sm"
            disabled={!canContinue}
            onClick={() => void runContinueWithSidecar()}
          >
            {t.serviceDialogContinueSidecar}
          </Button>
          <Button
            size="sm"
            disabled={checking}
            onClick={() => void runServiceInstall(remedy, 'dialog')}
          >
            {working && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            <span>{remedyButtonLabel(remedy, t)}</span>
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
