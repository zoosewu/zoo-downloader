// The status bar: counts, the overall speed (click it to change the overall limit), version.
import React, { useState } from 'react';
import { Box, ButtonBase, Typography } from '@mui/material';
import { useAtomValue } from 'jotai';
import { useTranslation } from 'react-i18next';
import { taskCountsAtom } from '../stores/downloadStore';
import { formatSpeed } from '../utils/downloadCalculations';
import { SpeedLimitPopover, useOverallSpeedLimit } from './SpeedLimit';
import { version } from '../../package.json';

const Footer: React.FC = () => {
  const { t } = useTranslation();
  const counts = useAtomValue(taskCountsAtom);
  const limit = useOverallSpeedLimit();
  const [limitAt, setLimitAt] = useState<HTMLElement | null>(null);

  return (
    <Box
      sx={{
        height: 24,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        px: 1.5,
        borderTop: 1,
        borderColor: 'divider',
        backgroundColor: 'background.paper',
        fontSize: '0.75rem',
        // Changing counts and speed keep their width.
        fontVariantNumeric: 'tabular-nums',
      }}
    >
      {/* Left side - Download statistics */}
      <Box sx={{ display: 'flex', gap: 3, alignItems: 'center' }}>
        <Typography variant="caption">
          {t('downloads.statistics.totalTasks')}: <strong>{counts.total}</strong>
        </Typography>
        <Typography variant="caption">
          {t('downloads.statistics.activeDownloads')}: <strong>{counts.running}</strong>
        </Typography>
        <Typography variant="caption">
          {t('downloads.statistics.completedDownloads')}: <strong>{counts.completed}</strong>
        </Typography>
        <ButtonBase
          onClick={(e) => setLimitAt(e.currentTarget)}
          sx={{ px: 0.75, mx: -0.75, borderRadius: 1, '&:hover': { bgcolor: 'action.hover' } }}
        >
          <Typography variant="caption">
            {t('downloads.statistics.currentSpeed')}: <strong>{formatSpeed(counts.speed)}</strong>
            {limit.value !== null && (
              <Box component="span" sx={{ color: 'text.secondary' }}>
                {' · '}
                {t('downloads.limit', { speed: formatSpeed(limit.value * 1024) })}
              </Box>
            )}
          </Typography>
        </ButtonBase>
      </Box>
      <SpeedLimitPopover
        open={limitAt !== null}
        anchorEl={limitAt}
        onClose={() => setLimitAt(null)}
        anchorOrigin={{ vertical: 'top', horizontal: 'left' }}
        transformOrigin={{ vertical: 'bottom', horizontal: 'left' }}
        label={t('settings.speedLimit')}
        {...limit}
      />

      {/* Right side - app info */}
      <Box sx={{ display: 'flex', gap: 2, alignItems: 'center' }}>
        <Typography variant="caption" color="text.secondary">
          Zoo Downloader v{version}
        </Typography>
      </Box>
    </Box>
  );
};

export default Footer;
