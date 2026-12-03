import { Activity, Languages, Palette, Shield } from 'lucide-react'

import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { ProbeBudgetSettings } from '@/features/settings/ProbeBudgetSettings'
import { ServiceModeCard } from '@/features/settings/ServiceModeCard'
import { useT } from '@/locales/messages'
import { type AppLocale, useLocaleStore } from '@/stores/localeStore'
import {
  type PriorityModifierKey,
  modifierLabel,
  usePreferencesStore,
} from '@/stores/preferencesStore'
import { useRoutingStore } from '@/stores/routingStore'
import { type ThemePreference, useThemeStore } from '@/stores/themeStore'

const LOCALE_OPTIONS: Array<{ value: AppLocale; label: string }> = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en-US', label: 'English' },
]

const MODIFIER_OPTIONS: PriorityModifierKey[] = ['ctrl', 'shift', 'alt']

export function SettingsFeature() {
  const t = useT()
  const probe = useRoutingStore((s) => s.probe)
  const probePort = useRoutingStore((s) => s.probePort)
  const budget = useRoutingStore((s) => s.budget)
  const saveProbe = useRoutingStore((s) => s.saveProbe)

  const theme = useThemeStore((s) => s.preference)
  const setTheme = useThemeStore((s) => s.setPreference)
  const locale = useLocaleStore((s) => s.locale)
  const setLocale = useLocaleStore((s) => s.setLocale)
  const priorityModifier = usePreferencesStore((s) => s.priorityModifier)
  const setPriorityModifier = usePreferencesStore((s) => s.setPriorityModifier)

  const themeOptions: Array<{ value: ThemePreference; label: string }> = [
    { value: 'system', label: t.themeSystem },
    { value: 'light', label: t.themeLightDesc },
    { value: 'dark', label: t.themeDarkDesc },
  ]

  return (
    <div className="flex flex-col gap-6">
      <div>
        <h1 className="text-lg font-semibold text-foreground">
          {t.settingsTitle}
        </h1>
        <p className="text-xs text-muted-foreground">{t.settingsSubtitle}</p>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <ServiceModeCard />

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Shield className="h-4 w-4 text-primary" />
              <span>{t.settingsDnsTitle}</span>
            </CardTitle>
            <CardDescription>{t.settingsDnsDesc}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2 text-xs text-muted-foreground">
            <p className="text-foreground">
              {t.settingsDnsCurrentStatus}
              <strong className="text-success">
                {t.settingsDnsStatusHighlight}
              </strong>
            </p>
            <p>• {t.settingsDnsBullet1}</p>
            <p>• {t.settingsDnsBullet2}</p>
          </CardContent>
        </Card>
      </div>

      {probe && (
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Activity className="h-4 w-4 text-primary" />
              <span>{t.settingsProbeTitle}</span>
            </CardTitle>
            <CardDescription>{t.settingsProbeDesc}</CardDescription>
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
            <Languages className="h-4 w-4 text-primary" />
            <span>{t.languageCardTitle}</span>
          </CardTitle>
          <CardDescription>{t.languageCardDesc}</CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-4 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-medium text-foreground">
              {t.languageLabel}
            </span>
            <div className="flex gap-2">
              {LOCALE_OPTIONS.map((opt) => (
                <Button
                  key={opt.value}
                  size="sm"
                  variant={locale === opt.value ? 'default' : 'outline'}
                  onClick={() => setLocale(opt.value)}
                >
                  {opt.label}
                </Button>
              ))}
            </div>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-medium text-foreground">
              {t.priorityKeyLabel}
            </span>
            <div className="flex gap-2">
              {MODIFIER_OPTIONS.map((modKey) => (
                <Button
                  key={modKey}
                  size="sm"
                  variant={priorityModifier === modKey ? 'default' : 'outline'}
                  onClick={() => setPriorityModifier(modKey)}
                >
                  {modifierLabel(modKey)}
                </Button>
              ))}
            </div>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            <Palette className="h-4 w-4 text-primary" />
            <span>{t.settingsThemeTitle}</span>
          </CardTitle>
          <CardDescription>{t.settingsThemeDesc}</CardDescription>
        </CardHeader>
        <CardContent className="flex gap-2">
          {themeOptions.map((opt) => (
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
