// Speed limits in KB/s: the overall one (settings, the footer), the overall one while the user is
// away, and a download's own (its menu).
import { useId, type ReactNode } from 'react';
import { Box, Popover, Typography, type PopoverProps } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAtomValue } from 'jotai';
import { ChoiceField, FieldName, NumberField } from './settings/fields';
import { settingsAtom } from '../stores/settingsStore';
import { useUpdateSettings } from '../hooks/useUpdateSettings';
import { useAway } from '../hooks/useAway';
import type { AwayMode } from '../backend';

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

/** The overall limit while the user is away: as usual, none, or a number of KB/s. */
export function AwayLimitField() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const supported = useAway()?.supported ?? true;
  return (
    <Box sx={{ display: 'flex', gap: 1, alignItems: 'center' }}>
      {settings.awayMode === 'fixed' && (
        <NumberField
          value={settings.awayLimitKbps ?? DEFAULT_KBPS}
          min={1}
          unit="KB/s"
          disabled={!supported}
          onCommit={(n) => n !== null && update({ awayLimitKbps: n })}
        />
      )}
      <ChoiceField<AwayMode>
        value={settings.awayMode}
        minWidth={120}
        disabled={!supported}
        onChange={(awayMode) =>
          update(awayMode === 'fixed' ? { awayMode, awayLimitKbps: settings.awayLimitKbps ?? DEFAULT_KBPS } : { awayMode })
        }
        options={[
          { value: 'same', label: t('settings.away.same') },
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
  children,
  ...popover
}: {
  label: string;
  value: number | null;
  remembered?: number | null;
  onChange: (kbps: number | null) => void;
  /** Under the field. */
  children?: ReactNode;
} & Pick<PopoverProps, 'open' | 'onClose' | 'anchorEl' | 'anchorReference' | 'anchorPosition' | 'anchorOrigin' | 'transformOrigin'>) {
  const name = useId();
  return (
    <Popover {...popover} slotProps={{ paper: { role: 'dialog', 'aria-labelledby': name } }}>
      <Box sx={{ p: 2, display: 'flex', flexDirection: 'column', gap: 1.5 }}>
        <Typography id={name} variant="subtitle2">
          {label}
        </Typography>
        <FieldName value={name}>
          <SpeedLimitField value={value} remembered={remembered} onChange={onChange} />
        </FieldName>
        {children}
      </Box>
    </Popover>
  );
}
