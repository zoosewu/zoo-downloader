// Settings → General: language, theme and size, and how the app runs on the computer. App updates are on the About tab.
import { IconButton, MenuItem, Select, Switch, Tooltip, Typography } from '@mui/material';
import FolderOpenIcon from '@mui/icons-material/FolderOpen';
import { useTranslation } from 'react-i18next';
import { useAtomValue, useSetAtom } from 'jotai';
import { settingsAtom } from '../stores/settingsStore';
import { backend, type Theme } from '../backend';
import { SectionedPanel, SettingRow, SettingsGroup } from './settings/layout';
import { ChoiceField } from './settings/fields';
import { settingsNoticeAtom, useUpdateSettings } from '../hooks/useUpdateSettings';
import { applyLanguage, languagesAtom, loadUserLocales, localeProblemsAtom } from '../utils/languages';

type Startup = 'off' | 'window' | 'tray';
type Notify = 'off' | 'finished' | 'all';

const ZOOMS = [80, 90, 100, 110, 125, 150, 175, 200];

export default function GeneralSettings() {
  const { t } = useTranslation();
  return (
    <SectionedPanel
      id="general"
      sections={[
        { id: 'appearance', label: t('settings.section.appearance'), content: <Appearance /> },
        { id: 'system', label: t('settings.section.system'), content: <System /> },
      ]}
    />
  );
}

function Appearance() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const notify = useSetAtom(settingsNoticeAtom);
  const languages = useAtomValue(languagesAtom);
  const localeProblems = useAtomValue(localeProblemsAtom);

  const setLanguage = async (language: string) => {
    const next = await update({ language });
    if (next) await applyLanguage(next.language);
  };

  return (
    <SettingsGroup>
      <SettingRow
        label={t('settings.language')}
        description={
          localeProblems.length > 0 &&
          localeProblems.map((p) => (
            <Typography key={p.file} variant="caption" color="error" component="div">
              {t('settings.languageFileError', { file: p.file, message: p.message })}
            </Typography>
          ))
        }
        control={
          <>
            <Tooltip title={t('settings.languageFolder')}>
              <IconButton size="small" onClick={() => backend.locales.openFolder().catch((e) => notify({ severity: 'error', text: e.message }))}>
                <FolderOpenIcon fontSize="small" />
              </IconButton>
            </Tooltip>
            <Select
              size="small"
              value={settings.language}
              displayEmpty
              sx={{ minWidth: 200 }}
              onOpen={() => loadUserLocales().catch((e) => console.error('Failed to load language files:', e.message))}
              onChange={(e) => setLanguage(e.target.value)}
            >
              <MenuItem value="">{t('settings.languageSystem')}</MenuItem>
              {languages.map((l) => (
                <MenuItem key={l.code} value={l.code}>
                  {l.name}
                </MenuItem>
              ))}
              {/* A saved language whose file is gone: keep it selectable as it is. */}
              {settings.language && !languages.some((l) => l.code === settings.language) && (
                <MenuItem value={settings.language}>{settings.language}</MenuItem>
              )}
            </Select>
          </>
        }
      />
      <SettingRow
        label={t('settings.theme')}
        control={
          <ChoiceField<Theme>
            value={settings.theme}
            onChange={(theme) => update({ theme })}
            options={[
              { value: 'system', label: t('settings.themeSystem') },
              { value: 'light', label: t('settings.themeLight') },
              { value: 'dark', label: t('settings.themeDark') },
            ]}
          />
        }
      />
      <SettingRow
        label={t('settings.zoom')}
        control={
          <ChoiceField
            value={String(settings.uiZoom)}
            onChange={(zoom) => update({ uiZoom: Number(zoom) })}
            // A size from a hand-edited file stays selectable as it is.
            options={[...new Set([...ZOOMS, settings.uiZoom])].sort((a, b) => a - b).map((z) => ({ value: String(z), label: `${z}%` }))}
          />
        }
      />
    </SettingsGroup>
  );
}

function System() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const notify: Notify = !settings.enableNotifications ? 'off' : settings.notifyStart ? 'all' : 'finished';
  const startup: Startup = !settings.launchAtStartup ? 'off' : settings.startInTray && settings.enableSystemTray ? 'tray' : 'window';

  return (
    <SettingsGroup>
      <SettingRow
        label={t('settings.notifications')}
        control={
          <ChoiceField<Notify>
            value={notify}
            onChange={(next) => update({ enableNotifications: next !== 'off', notifyStart: next === 'all' })}
            options={[
              { value: 'off', label: t('settings.notify.off') },
              { value: 'finished', label: t('settings.notify.finished') },
              { value: 'all', label: t('settings.notify.all') },
            ]}
          />
        }
      />
      <SettingRow
        label={t('settings.systemTray')}
        control={<Switch checked={settings.enableSystemTray} onChange={(e) => update({ enableSystemTray: e.target.checked })} />}
      />
      <SettingRow
        label={t('settings.deleteFiles.label')}
        control={
          <ChoiceField<'trash' | 'permanent'>
            value={settings.deleteToTrash ? 'trash' : 'permanent'}
            onChange={(next) => update({ deleteToTrash: next === 'trash' })}
            options={[
              { value: 'trash', label: t('settings.deleteFiles.trash') },
              { value: 'permanent', label: t('settings.deleteFiles.permanent') },
            ]}
          />
        }
      />
      <SettingRow
        label={t('settings.startup.label')}
        control={
          <ChoiceField<Startup>
            value={startup}
            onChange={(next) => update({ launchAtStartup: next !== 'off', startInTray: next === 'tray' })}
            options={[
              { value: 'off', label: t('settings.startup.off') },
              { value: 'window', label: t('settings.startup.window') },
              { value: 'tray', label: t('settings.startup.tray'), disabled: !settings.enableSystemTray },
            ]}
          />
        }
      />
    </SettingsGroup>
  );
}
