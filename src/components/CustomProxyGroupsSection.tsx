import { GripVertical, Layers, Pencil, Plus, Trash2 } from 'lucide-react'
import { useState } from 'react'

import type { CustomProxyGroup } from '@/api/chain'
import { ProxyGroupEditorDialog } from '@/components/ProxyGroupEditorDialog'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { startAssetDrag } from '@/features/chain-workbench/dnd'
import { useT } from '@/locales/messages'
import { useTopologyStore } from '@/stores/topologyStore'

interface CustomProxyGroupsSectionProps {
  compact?: boolean
}

export function CustomProxyGroupsSection({
  compact = false,
}: CustomProxyGroupsSectionProps) {
  const t = useT()
  const customGroups = useTopologyStore((s) => s.customGroups)
  const chainExits = useTopologyStore((s) => s.chainExits)
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const subscriptionExcludedNodes = useTopologyStore(
    (s) => s.subscriptionExcludedNodes,
  )
  const saveCustomGroups = useTopologyStore((s) => s.saveCustomGroups)

  const [dialogOpen, setDialogOpen] = useState(false)
  const [editingGroup, setEditingGroup] = useState<CustomProxyGroup | null>(
    null,
  )

  const handleOpenCreate = () => {
    setEditingGroup(null)
    setDialogOpen(true)
  }

  const handleOpenEdit = (group: CustomProxyGroup) => {
    setEditingGroup(group)
    setDialogOpen(true)
  }

  const handleSaveGroup = async (group: CustomProxyGroup): Promise<boolean> => {
    const exists = customGroups.some((g) => g.id === group.id)
    const next = exists
      ? customGroups.map((g) => (g.id === group.id ? group : g))
      : [...customGroups, group]
    return saveCustomGroups(next)
  }

  const handleDeleteGroup = (groupId: string) => {
    void saveCustomGroups(customGroups.filter((g) => g.id !== groupId))
  }

  const listBody =
    customGroups.length === 0 ? (
      <p className="text-[11px] text-muted-foreground">{t.customGroupEmpty}</p>
    ) : (
      <div className="flex flex-col gap-1.5">
        {customGroups.map((group) => (
          <div
            key={group.id}
            draggable={compact}
            onDragStart={
              compact
                ? (e) =>
                    startAssetDrag(e, {
                      kind: 'customGroup',
                      groupId: group.id,
                      label: group.name,
                      hasPhysicalMembers: group.members.length > 0,
                    })
                : undefined
            }
            className={
              compact
                ? 'flex cursor-grab items-center justify-between gap-2 rounded-lg border border-border bg-background/60 px-2.5 py-2 text-xs transition-colors hover:border-primary/40 active:cursor-grabbing'
                : 'flex items-center justify-between gap-2 rounded-lg border border-border bg-background/60 px-2.5 py-2 text-xs'
            }
          >
            {compact && (
              <GripVertical className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            )}
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="truncate font-medium text-foreground">
                  {group.name}
                </span>
                <Badge variant="outline">{group.groupType}</Badge>
              </div>
              <p className="mt-0.5 text-[11px] text-muted-foreground">
                {group.exitIds.length}
                {t.customGroupExitsSuffix} · {group.members.length}
                {t.customGroupMembersSuffix}
              </p>
            </div>
            <div
              className="flex shrink-0 items-center gap-1"
              draggable={false}
              onDragStart={(e) => e.stopPropagation()}
            >
              <Button
                size="sm"
                variant="ghost"
                title={t.customGroupEditBtn}
                onClick={() => handleOpenEdit(group)}
              >
                <Pencil className="h-3 w-3" />
              </Button>
              <Button
                size="sm"
                variant="ghost"
                title={t.customGroupDeleteBtn}
                onClick={() => handleDeleteGroup(group.id)}
              >
                <Trash2 className="h-3 w-3 text-destructive" />
              </Button>
            </div>
          </div>
        ))}
      </div>
    )

  return (
    <>
      {compact ? (
        <div className="flex flex-col gap-2 rounded-lg border border-border bg-background/60 p-2.5">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
              <Layers className="h-3.5 w-3.5 text-primary" />
              <span>
                {t.customGroupSectionTitle} ({customGroups.length})
              </span>
            </span>
            <Button size="sm" variant="outline" onClick={handleOpenCreate}>
              <Plus className="h-3 w-3" />
              <span>{t.customGroupNewBtn}</span>
            </Button>
          </div>
          {listBody}
        </div>
      ) : (
        <Card>
          <CardHeader className="flex flex-row items-center justify-between gap-4">
            <div>
              <CardTitle className="flex items-center gap-2">
                <Layers className="h-4 w-4 text-primary" />
                <span>
                  {t.customGroupSectionTitle} ({customGroups.length})
                </span>
              </CardTitle>
              <CardDescription>{t.customGroupSectionDesc}</CardDescription>
            </div>
            <Button size="sm" onClick={handleOpenCreate}>
              <Plus className="h-3.5 w-3.5" />
              <span>{t.customGroupNewBtn}</span>
            </Button>
          </CardHeader>
          <CardContent>{listBody}</CardContent>
        </Card>
      )}

      <ProxyGroupEditorDialog
        open={dialogOpen}
        onOpenChange={setDialogOpen}
        initialGroup={editingGroup}
        chainExits={chainExits}
        subscriptions={subscriptions}
        excludedRelayNodes={subscriptionExcludedNodes}
        onSave={handleSaveGroup}
      />
    </>
  )
}
