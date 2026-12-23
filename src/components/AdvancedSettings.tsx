// Settings → Advanced: the default User-Agent, and the settings file (export, import, defaults).
import { Button, Dialog, DialogActions, DialogContent, DialogContentText, DialogTitle } from '@mui/material';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAtomValue, useSetAtom } from 'jotai';
import { open, save } from '@tauri-apps/plugin-dialog';
import { backend, type ImportPreview } from '../backend';
import PropertyList from './PropertyList';
import { settingsAtom } from '../stores/settingsStore';
import UserAgentField from './UserAgentField';
import { SectionedPanel, SettingRow, SettingsGroup } from './settings/layout';
import { settingsNoticeAtom, useUpdateSettings } from '../hooks/useUpdateSettings';
import { applyLanguage } from '../utils/languages';

export default function AdvancedSettings() {
  const { t } = useTranslation();
  return (
    <SectionedPanel
      id="advanced"
      sections={[
        { id: 'userAgent', label: t('headers.userAgent'), content: <UserAgent /> },
        { id: 'file', label: t('settings.section.file'), content: <SettingsFile /> },
      ]}
    />
  );
}

function UserAgent() {
  const { t } = useTranslation();
  const saved = useAtomValue(settingsAtom).userAgent ?? '';
  const update = useUpdateSettings();
  const [value, setValue] = useState(saved);
  useEffect(() => setValue(saved), [saved]);

  const commit = () => {
    const next = value.trim() ? value : null;
    if (next !== (saved || null)) update({ userAgent: next });
  };

  return (
    <SettingsGroup>
      <SettingRow label={t('headers.userAgent')} description={t('settings.userAgentHelp')}>
        {/* Saved when the field is left: typing a long one sends nothing until then. */}
        <div onBlur={commit}>
          <UserAgentField bare value={value} onChange={setValue} placeholder={t('headers.userAgentDefault')} />
        </div>
      </SettingRow>
    </SettingsGroup>
  );
}

function SettingsFile() {
  const { t } = useTranslation();
  const setSettings = useSetAtom(settingsAtom);
  const notify = useSetAtom(settingsNoticeAtom);
  const update = useUpdateSettings();
  const [confirmReset, setConfirmReset] = useState(false);
  const [pending, setPending] = useState<{ path: string; preview: ImportPreview } | null>(null);

  const run = (action: () => Promise<string | null>, failure: string) => async () => {
    try {
      const done = await action();
      if (done) notify({ severity: 'success', text: done });
    } catch (e) {
      notify({ severity: 'error', text: `${failure}: ${e instanceof Error ? e.message : String(e)}` });
    }
  };
  /** Replaced settings: the language may have changed with them. */
  const replaced = async (next: Awaited<ReturnType<typeof backend.settings.reset>>) => {
    setSettings(next);
    await applyLanguage(next.language);
  };

  const exportFile = run(async () => {
    const path = await save({ filters: [{ name: 'JSON', extensions: ['json'] }], defaultPath: 'zoo-downloader-settings.json' });
    if (!path) return null;
    await backend.settings.export(path);
    return t('settings.exportSuccess');
  }, t('settings.errors.exportFailed'));

  const chooseImport = run(async () => {
    const path = await open({ filters: [{ name: 'JSON', extensions: ['json'] }], multiple: false });
    if (typeof path !== 'string') return null;
    setPending({ path, preview: await backend.settings.importPreview(path) });
    return null;
  }, t('settings.errors.importFailed'));

  const importFile = (path: string) =>
    run(async () => {
      setPending(null);
      await update({}); // let a change still on its way land first
      const done = await backend.settings.import(path);
      await replaced(done.settings);
      if (done.failedSources.length === 0) return t('settings.importSuccess');
      const sources = done.failedSources.map(([source]) => source).join(', ');
      notify({ severity: 'warning', text: t('settings.importSourcesFailed', { sources }) });
      return null;
    }, t('settings.errors.importFailed'))();

  const reset = run(async () => {
    await replaced(await backend.settings.reset());
    return t('settings.resetSuccess');
  }, t('settings.errors.resetFailed'));

  return (
    <>
      <SettingsGroup>
        <SettingRow
          label={t('settings.section.file')}
          description={t('settings.fileHelp')}
          control={
            <>
              <Button variant="outlined" onClick={exportFile}>
                {t('settings.export')}
              </Button>
              <Button variant="outlined" onClick={chooseImport}>
                {t('settings.import')}
              </Button>
            </>
          }
        />
        <SettingRow
          label={t('settings.resetToDefaults')}
          description={t('settings.resetHelp')}
          control={
            <Button variant="outlined" color="warning" onClick={() => setConfirmReset(true)}>
              {t('settings.reset')}
            </Button>
          }
        />
      </SettingsGroup>
      {pending && <ImportDialog preview={pending.preview} onCancel={() => setPending(null)} onImport={() => importFile(pending.path)} />}
      <Dialog open={confirmReset} onClose={() => setConfirmReset(false)}>
        <DialogContent>
          <DialogContentText>{t('settings.confirmReset')}</DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setConfirmReset(false)}>{t('common.cancel')}</Button>
          <Button
            color="warning"
            onClick={() => {
              setConfirmReset(false);
              reset();
            }}
          >
            {t('settings.reset')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}

/** What an import changes, before it does. */
function ImportDialog({ preview, onCancel, onImport }: { preview: ImportPreview; onCancel: () => void; onImport: () => void }) {
  const { t } = useTranslation();
  const label = (key: string) => t(`settings.importItems.${key}`);
  const items = [
    preview.options.length > 0 && { label: label('options'), value: t('settings.importOptionsCount', { count: preview.options.length }) },
    preview.categories !== null && { label: label('categories'), value: t('settings.importReplaced', { count: preview.categories }) },
    preview.siteSettings !== null && { label: label('sites'), value: t('settings.importReplaced', { count: preview.siteSettings }) },
    preview.proxies > 0 && { label: label('proxies'), value: t('settings.importAdded', { count: preview.proxies }) },
    preview.moduleSources.length > 0 && { label: label('sources'), value: preview.moduleSources.join(', '), mono: true },
  ];
  const changes = items.some(Boolean);
  return (
    <Dialog open onClose={onCancel} maxWidth="xs" fullWidth>
      <DialogTitle>{t('settings.importTitle')}</DialogTitle>
      <DialogContent>
        <DialogContentText sx={{ mb: changes ? 1.5 : 0 }}>{t(changes ? 'settings.importChanges' : 'settings.importNothing')}</DialogContentText>
        {changes && <PropertyList items={items} />}
      </DialogContent>
      <DialogActions>
        <Button onClick={onCancel}>{t('common.cancel')}</Button>
        <Button variant="contained" onClick={onImport} disabled={!changes}>
          {t('settings.import')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
