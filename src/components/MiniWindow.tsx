// The page of the mini window: the overall speed and how many downloads run, always on top.
// It follows the backend's events like the main page and changes nothing.
import { useEffect, useState } from 'react';
import { Box, CssBaseline, IconButton, ThemeProvider, Tooltip, Typography } from '@mui/material';
import CloseIcon from '@mui/icons-material/Close';
import OpenIcon from '@mui/icons-material/OpenInFull';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useAtomValue, useSetAtom } from 'jotai';
import { useTranslation } from 'react-i18next';
import { backend, type AppSettings } from '../backend';
import { useAppTheme } from '../hooks/useAppTheme';
import { useDownloadSync } from '../hooks/useDownloadSync';
import { taskCountsAtom } from '../stores/downloadStore';
import { settingsAtom } from '../stores/settingsStore';
import { formatSpeed } from '../utils/downloadCalculations';
import { loadUserLocales, showLanguage } from '../utils/languages';
import { waitForTauri } from '../utils/tauri';

const warn = (error: Error) => console.warn('[mini window]', error.message);

export default function MiniWindow() {
  const { t } = useTranslation();
  const theme = useAppTheme();
  const [ready, setReady] = useState(false);
  const setSettings = useSetAtom(settingsAtom);
  const counts = useAtomValue(taskCountsAtom);

  useEffect(() => {
    waitForTauri().then(setReady);
  }, []);
  useDownloadSync(ready);

  // The language and theme, and their changes in the main window.
  useEffect(() => {
    if (!ready) return;
    let disposed = false;
    let stop: (() => void) | undefined;
    const apply = async (settings: AppSettings) => {
      setSettings(settings);
      await showLanguage(settings.language);
    };
    backend.events.onSettingsChanged((next) => void apply(next)).then((unlisten) => (disposed ? unlisten() : (stop = unlisten)));
    loadUserLocales()
      .catch(warn)
      .then(() => backend.settings.get())
      .then(apply)
      .catch(warn);
    return () => {
      disposed = true;
      stop?.();
    };
  }, [ready, setSettings]);

  return (
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <Box
        component="main"
        // Drag it anywhere but the buttons.
        onMouseDown={(e) => e.button === 0 && !(e.target as Element).closest('button') && getCurrentWindow().startDragging().catch(warn)}
        sx={{
          height: '100vh',
          display: 'flex',
          alignItems: 'center',
          gap: 1,
          pl: 1.5,
          pr: 0.5,
          border: 1,
          borderColor: 'divider',
          bgcolor: 'background.paper',
          overflow: 'hidden',
          whiteSpace: 'nowrap',
          cursor: 'default',
          // Changing numbers keep their width.
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        <Typography variant="subtitle2">{formatSpeed(counts.speed)}</Typography>
        <Typography variant="caption" color="text.secondary" noWrap sx={{ flex: 1 }}>
          {t('mini.running', { count: counts.running })}
        </Typography>
        <Tooltip title={t('mini.openMain')}>
          <IconButton onClick={() => backend.app.show().catch(warn)}>
            <OpenIcon sx={{ fontSize: 14 }} />
          </IconButton>
        </Tooltip>
        <Tooltip title={t('common.close')}>
          <IconButton onClick={() => backend.app.toggleMiniWindow().catch(warn)}>
            <CloseIcon sx={{ fontSize: 16 }} />
          </IconButton>
        </Tooltip>
      </Box>
    </ThemeProvider>
  );
}
