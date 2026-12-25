// Settings → Downloads: where and how fast, what happens to new links, how particular sites are
// downloaded, the browser extension, and retrying.
import { Box, Button, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAtomValue } from 'jotai';
import { open } from '@tauri-apps/plugin-dialog';
import { settingsAtom } from '../stores/settingsStore';
import BrowserExtensionSection from './BrowserExtensionSection';
import SiteSettings from './SiteSettings';
import { SectionedPanel, SettingRow, SettingsGroup } from './settings/layout';
import { ChoiceField, NumberField, SwitchField } from './settings/fields';
import { AwayLimitField, SpeedLimitField, useOverallSpeedLimit } from './SpeedLimit';
import { useAway } from '../hooks/useAway';
import { useUpdateSettings } from '../hooks/useUpdateSettings';

type Clipboard = 'off' | 'ask' | 'start';
type LinkAction = 'ask' | 'start';

export default function DownloadSettings() {
  const { t } = useTranslation();
  return (
    <SectionedPanel
      id="downloads"
      sections={[
        { id: 'download', label: t('settings.section.download'), content: <Download /> },
        { id: 'links', label: t('settings.section.links'), content: <Links /> },
        { id: 'sites', label: t('settings.section.sites'), content: <SiteSettings /> },
        { id: 'extension', label: t('settings.extension.title'), content: <BrowserExtensionSection /> },
        { id: 'retry', label: t('settings.autoRetry'), content: <Retry /> },
      ]}
    />
  );
}

function Download() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const overall = useOverallSpeedLimit();
  const awaySupported = useAway()?.supported ?? true;

  const pickFolder = async () => {
    const selected = await open({ directory: true, multiple: false, defaultPath: settings.defaultDownloadDir });
    if (typeof selected === 'string') update({ defaultDownloadDir: selected });
  };

  return (
    <SettingsGroup>
      <SettingRow
        label={t('settings.downloadPath')}
        description={
          <Box component="span" sx={{ fontFamily: 'monospace', wordBreak: 'break-all', userSelect: 'text' }}>
            {settings.defaultDownloadDir}
          </Box>
        }
        control={
          <Button variant="outlined" onClick={pickFolder}>
            {t('settings.selectPath')}
          </Button>
        }
      />
      <SettingRow
        label={t('settings.maxConcurrent')}
        control={
          <NumberField
            value={settings.maxConcurrentDownloads}
            min={1}
            allowEmpty
            placeholder={t('settings.unlimited')}
            onCommit={(maxConcurrentDownloads) => update({ maxConcurrentDownloads })}
          />
        }
      />
      <SettingRow
        label={t('settings.maxThreads')}
        control={<NumberField value={settings.threadCount} min={1} max={32} onCommit={(n) => update({ threadCount: n ?? 8 })} />}
      />
      <SettingRow label={t('settings.speedLimit')} control={<SpeedLimitField {...overall} />} />
      <SettingRow
        label={t('settings.away.title')}
        description={awaySupported ? undefined : t('settings.away.unsupported')}
        disabled={!awaySupported}
        control={<AwayLimitField />}
      />
      <SettingRow
        label={t('settings.away.minutes')}
        disabled={!awaySupported}
        control={
          <NumberField
            value={settings.awayMinutes}
            min={1}
            max={120}
            unit={t('settings.minutes')}
            disabled={!awaySupported}
            onCommit={(n) => update({ awayMinutes: n ?? 1 })}
          />
        }
      />
    </SettingsGroup>
  );
}

function Links() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const clipboard: Clipboard = !settings.enableClipboardMonitoring ? 'off' : settings.autoStartCopied ? 'start' : 'ask';
  const actions = [
    { value: 'ask' as const, label: t('settings.links.ask') },
    { value: 'start' as const, label: t('settings.links.start') },
  ];

  return (
    <>
      <SettingsGroup>
        <SettingRow
          label={t('settings.links.copied')}
          control={
            <ChoiceField<Clipboard>
              value={clipboard}
              onChange={(next) => update({ enableClipboardMonitoring: next !== 'off', autoStartCopied: next === 'start' })}
              options={[{ value: 'off', label: t('settings.links.ignore') }, ...actions]}
            />
          }
        />
        <SettingRow
          label={t('settings.links.browser')}
          control={
            <ChoiceField<LinkAction>
              value={settings.autoStartBrowser ? 'start' : 'ask'}
              onChange={(next) => update({ autoStartBrowser: next === 'start' })}
              options={actions}
            />
          }
        />
      </SettingsGroup>
      <Typography variant="caption" color="text.secondary">
        {t('settings.links.help')}
      </Typography>
    </>
  );
}

function Retry() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const off = !settings.autoRetryEnabled;

  return (
    <SettingsGroup>
      <SettingRow
        label={t('settings.autoRetry')}
        control={<SwitchField checked={settings.autoRetryEnabled} onChange={(autoRetryEnabled) => update({ autoRetryEnabled })} />}
      />
      <SettingRow
        label={t('settings.maxRetryCount')}
        disabled={off}
        control={<NumberField value={settings.maxRetryCount} min={1} max={10} disabled={off} onCommit={(n) => update({ maxRetryCount: n ?? 3 })} />}
      />
      <SettingRow
        label={t('settings.retryInterval')}
        disabled={off}
        control={
          <NumberField
            value={settings.retryIntervalSecs}
            min={1}
            max={60}
            unit={t('settings.seconds')}
            width={140}
            disabled={off}
            onCommit={(n) => update({ retryIntervalSecs: n ?? 5 })}
          />
        }
      />
    </SettingsGroup>
  );
}
