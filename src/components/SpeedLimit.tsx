// Speed limits in KB/s: the overall one (settings, the footer) and a download's own (its menu).
import { Box, Popover, Typography, type PopoverProps } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAtomValue } from 'jotai';
import { ChoiceField, NumberField } from './settings/fields';
import { settingsAtom } from '../stores/settingsStore';
import { useUpdateSettings } from '../hooks/useUpdateSettings';

/** Offered when a limit is turned on and none was set before. */
const DEFAULT_KBPS = 1024;

/**
 * No limit, or a number of KB/s. `remembered` is what turning the limit back on starts from
 * (the overall limit keeps its number while off).
 */
export function SpeedLimitField({
  value,
  remembered,
  onChange,
}: {
  value: number | null;
  remembered?: number | null;
  onChange: (kbps: number | null) => void;
}) {
  const { t } = useTranslation();
  return (
    <Box sx={{ display: 'flex', gap: 1, alignItems: 'center' }}>
      {value !== null && <NumberField value={value} min={1} unit="KB/s" onCommit={(n) => n !== null && onChange(n)} />}
      <ChoiceField
        value={value === null ? 'unlimited' : 'fixed'}
        minWidth={120}
        onChange={(mode) => onChange(mode === 'fixed' ? (remembered ?? value ?? DEFAULT_KBPS) : null)}
        options={[
          { value: 'unlimited', label: t('settings.unlimited') },
          { value: 'fixed', label: t('settings.fixed') },
        ]}
      />
    </Box>
  );
}

/** The overall limit, as `SpeedLimitField` takes it. */
export function useOverallSpeedLimit() {
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  return {
    value: settings.speedLimitMode === 'fixed' ? settings.speedLimitKbps : null,
    remembered: settings.speedLimitKbps,
    onChange: (kbps: number | null) =>
      update(kbps === null ? { speedLimitMode: 'unlimited' } : { speedLimitMode: 'fixed', speedLimitKbps: kbps }),
  };
}

/** A `SpeedLimitField` with its name, over the page. */
export function SpeedLimitPopover({
  label,
  value,
  remembered,
  onChange,
  ...popover
}: {
  label: string;
  value: number | null;
  remembered?: number | null;
  onChange: (kbps: number | null) => void;
} & Pick<PopoverProps, 'open' | 'onClose' | 'anchorEl' | 'anchorReference' | 'anchorPosition' | 'anchorOrigin' | 'transformOrigin'>) {
  return (
    <Popover {...popover}>
      <Box sx={{ p: 2, display: 'flex', flexDirection: 'column', gap: 1.5 }}>
        <Typography variant="subtitle2">{label}</Typography>
        <SpeedLimitField value={value} remembered={remembered} onChange={onChange} />
      </Box>
    </Popover>
  );
}
