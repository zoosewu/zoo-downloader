// The theme to show: the one the setting names, or the system's (following its changes).
import { useMediaQuery } from '@mui/material';
import { useAtomValue } from 'jotai';
import { themeAtom } from '../stores/settingsStore';
import { darkTheme, lightTheme } from '../styles/theme';

export function useAppTheme() {
  const setting = useAtomValue(themeAtom);
  const systemDark = useMediaQuery('(prefers-color-scheme: dark)', { noSsr: true });
  return setting === 'dark' || (setting === 'system' && systemDark) ? darkTheme : lightTheme;
}
