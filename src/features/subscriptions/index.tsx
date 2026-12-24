import { Download, FolderOpen, RefreshCw } from 'lucide-react'
import { useMemo, useState } from 'react'

import {
  createLocalProfile,
  deleteProfileById,
  enhanceProfiles,
  importLocalProfileFile,
  importProfileFromUrl,
  patchProfileSchedule,
  updateProfileById,
} from '@/api/routing'
import { normalizeCommandError } from '@/api/tauri'
import { CustomProxyGroupsSection } from '@/components/CustomProxyGroupsSection'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { DeepLinkImportBanner } from '@/features/subscriptions/DeepLinkImportBanner'
import { LocalYamlDialog } from '@/features/subscriptions/LocalYamlDialog'
import { ParsedSubscriptionCard } from '@/features/subscriptions/ParsedSubscriptionCard'
import { ProfileItemCard } from '@/features/subscriptions/ProfileItemCard'
import { SubscriptionNodesDialog } from '@/features/subscriptions/SubscriptionNodesDialog'
import { useT } from '@/locales/messages'
import { useRoutingStore } from '@/stores/routingStore'
import { useTopologyStore } from '@/stores/topologyStore'

export function SubscriptionsFeature() {
  const t = useT()
  const profiles = useRoutingStore((s) => s.profiles)
  const refreshProfiles = useRoutingStore((s) => s.refreshProfiles)
  const deepLinkImport = useRoutingStore((s) => s.deepLinkImport)
  const clearDeepLinkImport = useRoutingStore((s) => s.clearDeepLinkImport)
  const [dismissedReviewId, setDismissedReviewId] = useState<number | null>(
    null,
  )
  const subscriptions = useTopologyStore((s) => s.subscriptions)
  const subscriptionExcludedNodes = useTopologyStore(
    (s) => s.subscriptionExcludedNodes,
  )
  const setSubscriptionExcludedNodes = useTopologyStore(
    (s) => s.setSubscriptionExcludedNodes,
  )

  const [urlInput, setUrlInput] = useState('')
  const [localName, setLocalName] = useState('')
  const [localYaml, setLocalYaml] = useState('')
  const [localOpen, setLocalOpen] = useState(false)
  const [busyId, setBusyId] = useState<string | null>(null)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)
  const [manageTarget, setManageTarget] = useState<{
    sourceId: string
    isPostImport: boolean
  } | null>(null)

  const excludedSet = useMemo(
    () => new Set(subscriptionExcludedNodes),
    [subscriptionExcludedNodes],
  )

  const autoReviewTarget = useMemo(() => {
    if (
      deepLinkImport?.status !== 'succeeded' ||
      !deepLinkImport.uid ||
      dismissedReviewId === deepLinkImport.id
    ) {
      return null
    }
    const added = subscriptions.find(
      (s) => s.sourceId === deepLinkImport.uid && s.nodes.length > 0,
    )
    return added ? { sourceId: added.sourceId, isPostImport: true } : null
  }, [deepLinkImport, dismissedReviewId, subscriptions])

  const activeManageTarget = manageTarget ?? autoReviewTarget

  const openPostImportReview = (prevIds: Set<string>) => {
    const added = useTopologyStore
      .getState()
      .subscriptions.find((s) => !prevIds.has(s.sourceId) && s.nodes.length > 0)
    if (added) {
      setManageTarget({ sourceId: added.sourceId, isPostImport: true })
    }
  }

  const runAction = async (
    key: string,
    fn: () => Promise<void>,
    prevIdsForReview?: Set<string>,
  ) => {
    setBusyId(key)
    setErrorMsg(null)
    try {
      await fn()
      await refreshProfiles()
      if (prevIdsForReview) openPostImportReview(prevIdsForReview)
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    } finally {
      setBusyId(null)
    }
  }

  const handleImportUrl = () => {
    const trimmed = urlInput.trim()
    if (!trimmed) return
    const prevIds = new Set(subscriptions.map((s) => s.sourceId))
    void runAction(
      'import',
      async () => {
        await importProfileFromUrl(trimmed)
        setUrlInput('')
      },
      prevIds,
    )
  }

  const handleImportFile = async () => {
    const prevIds = new Set(subscriptions.map((s) => s.sourceId))
    setBusyId('import-file')
    setErrorMsg(null)
    try {
      const imported = await importLocalProfileFile()
      if (imported) {
        await refreshProfiles()
        openPostImportReview(prevIds)
      }
    } catch (error) {
      setErrorMsg(normalizeCommandError(error))
    } finally {
      setBusyId(null)
    }
  }

  const handleCreateLocal = () => {
    const name = localName.trim()
    if (!name || !localYaml.trim()) return
    const prevIds = new Set(subscriptions.map((s) => s.sourceId))
    void runAction(
      'create-local',
      async () => {
        await createLocalProfile(name, localYaml)
        setLocalName('')
        setLocalYaml('')
        setLocalOpen(false)
      },
      prevIds,
    )
  }

  const items = (profiles?.items ?? []).filter(
    (item) => item.type === 'remote' || item.type === 'local',
  )

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            {t.subsTitle}
          </h1>
          <p className="text-xs text-muted-foreground">{t.subsSubtitle}</p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            size="sm"
            variant="outline"
            disabled={busyId !== null}
            onClick={() => {
              void handleImportFile()
            }}
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>
              {busyId === 'import-file' ? t.importingBtn : t.importLocalFileBtn}
            </span>
          </Button>

          <LocalYamlDialog
            open={localOpen}
            busy={busyId === 'create-local'}
            name={localName}
            yaml={localYaml}
            onOpenChange={setLocalOpen}
            onNameChange={setLocalName}
            onYamlChange={setLocalYaml}
            onCreate={handleCreateLocal}
          />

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
            <span>{t.recompileBtn}</span>
          </Button>
        </div>
      </div>

      {errorMsg && (
        <div className="rounded-lg border border-destructive/40 bg-destructive/15 px-3.5 py-2 text-xs text-destructive">
          {t.actionFailedPrefix}
          {errorMsg}
        </div>
      )}

      {deepLinkImport && (
        <DeepLinkImportBanner
          event={deepLinkImport}
          onDismiss={clearDeepLinkImport}
        />
      )}

      <Card>
        <CardHeader>
          <CardTitle>{t.importUrlTitle}</CardTitle>
          <CardDescription>{t.importUrlDesc}</CardDescription>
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
            <span>{busyId === 'import' ? t.fetchingBtn : t.importSubBtn}</span>
          </Button>
        </CardContent>
      </Card>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>
              {t.profilesListTitle} ({items.length})
            </CardTitle>
            <CardDescription>{t.profilesListDesc}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2">
            {items.length === 0 ? (
              <p className="text-xs text-muted-foreground">{t.noProfilesTip}</p>
            ) : (
              items.map((item) => (
                <ProfileItemCard
                  key={item.uid ?? `${item.name ?? 'item'}-${item.type ?? 't'}`}
                  item={item}
                  busyId={busyId}
                  onUpdate={(uid) => {
                    void runAction(`update:${uid}`, async () => {
                      await updateProfileById(uid)
                    })
                  }}
                  onSaveSchedule={(uid, allowAutoUpdate, updateInterval) => {
                    void runAction(`schedule:${uid}`, async () => {
                      await patchProfileSchedule(
                        uid,
                        allowAutoUpdate,
                        updateInterval,
                      )
                    })
                  }}
                  onDelete={(uid) => {
                    void runAction(`delete:${uid}`, async () => {
                      await deleteProfileById(uid)
                    })
                  }}
                />
              ))
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>
              {t.parsedAssetsTitle} ({subscriptions.length})
            </CardTitle>
            <CardDescription>{t.parsedAssetsDesc}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2.5">
            {subscriptions.length === 0 ? (
              <p className="text-xs text-muted-foreground">
                {t.noParsedAssetsTip}
              </p>
            ) : (
              subscriptions.map((sub) => (
                <ParsedSubscriptionCard
                  key={sub.sourceId}
                  sub={sub}
                  excludedSet={excludedSet}
                  onManageNodes={(sourceId) =>
                    setManageTarget({ sourceId, isPostImport: false })
                  }
                />
              ))
            )}
          </CardContent>
        </Card>
      </div>

      <CustomProxyGroupsSection />

      <SubscriptionNodesDialog
        subscription={
          activeManageTarget
            ? (subscriptions.find(
                (s) => s.sourceId === activeManageTarget.sourceId,
              ) ?? null)
            : null
        }
        isPostImport={activeManageTarget?.isPostImport ?? false}
        excludedRelayNodes={subscriptionExcludedNodes}
        onClose={() => {
          if (manageTarget) {
            setManageTarget(null)
          } else if (deepLinkImport?.status === 'succeeded') {
            setDismissedReviewId(deepLinkImport.id)
          }
        }}
        onSaveExcluded={setSubscriptionExcludedNodes}
      />
    </div>
  )
}
