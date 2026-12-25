import { useTranslation } from 'react-i18next'
import type { AppSettings, UpdateState } from '../../../shared'
import { useBridgeCommand } from '../../hooks/useBridgeCommand'
import { Button, SectionTitle, SettingRow, Switch } from './SettingsPrimitives'

interface UpdateSettingsSectionProps {
  appVersion: string
  update: UpdateState
  settings: AppSettings
  onUpdate: (patch: Partial<AppSettings>) => void
  disabled: boolean
}

export function UpdateSettingsSection({
  appVersion,
  update,
  settings,
  onUpdate,
  disabled
}: UpdateSettingsSectionProps): React.JSX.Element {
  const { t } = useTranslation()
  const check = useBridgeCommand(() => window.easyVirtualDisplay.checkForUpdates())
  const install = useBridgeCommand(() => window.easyVirtualDisplay.installUpdate())
  const openReleasePage = useBridgeCommand(() => window.easyVirtualDisplay.openReleasePage())

  const { status, version, progress } = update
  const busy = status === 'checking' || status === 'downloading' || status === 'installing'
  const statusText =
    status === 'downloading' && progress !== null
      ? t('settings:update_status_downloading_progress', { progress })
      : t(`settings:update_status_${status}`, { version })

  return (
    <section>
      <SectionTitle>{t('settings:update_title')}</SectionTitle>
      <div className="bg-card border border-border rounded-lg divide-y divide-border">
        <div className="px-4">
          <SettingRow
            label={t('settings:current_version', { version: appVersion })}
            description={statusText}
          >
            <div className="flex items-center gap-2">
              <Button variant="ghost" size="sm" onClick={() => openReleasePage.mutate()}>
                {t('settings:view_release')}
              </Button>
              {status === 'available' ? (
                <Button size="sm" onClick={() => install.mutate()}>
                  {t('settings:install_update')}
                </Button>
              ) : (
                <Button variant="outline" size="sm" disabled={busy} onClick={() => check.mutate()}>
                  {t('settings:check_for_updates')}
                </Button>
              )}
            </div>
          </SettingRow>
        </div>
        <div className="px-4">
          <SettingRow
            label={t('settings:auto_check_updates')}
            description={t('settings:auto_check_updates_desc')}
          >
            <Switch
              aria-label={t('settings:auto_check_updates')}
              checked={settings.autoCheckUpdates}
              onCheckedChange={(v) => onUpdate({ autoCheckUpdates: v })}
              disabled={disabled}
            />
          </SettingRow>
        </div>
      </div>
    </section>
  )
}
