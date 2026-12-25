// The status bar: counts, the overall speed (click it to change the overall limit), what happens
// when every download is done (click to choose), the mini window, version.
import React, { useState } from 'react';
import { Box, ButtonBase, IconButton, Tooltip, Typography } from '@mui/material';
import MiniWindowIcon from '@mui/icons-material/PictureInPictureAltOutlined';
import { useAtomValue } from 'jotai';
import { useTranslation } from 'react-i18next';
import { taskCountsAtom } from '../stores/downloadStore';
import { formatSpeed } from '../utils/downloadCalculations';
import { AwayLimitField, SpeedLimitPopover, useOverallSpeedLimit } from './SpeedLimit';
import { useAway } from '../hooks/useAway';
import { settingsAtom } from '../stores/settingsStore';
import { WhenDoneMenu } from './WhenDone';
import { useWhenDone } from '../hooks/useWhenDone';
import { backend } from '../backend';
import { version } from '../../package.json';

/** Footer text that opens something. */
const FooterButton: React.FC<{ onClick: (e: React.MouseEvent<HTMLElement>) => void; children: React.ReactNode }> = ({ onClick, children }) => (
  <ButtonBase onClick={onClick} sx={{ px: 0.75, mx: -0.75, borderRadius: 1, '&:hover': { bgcolor: 'action.hover' } }}>
    <Typography variant="caption">{children}</Typography>
  </ButtonBase>
);

const Footer: React.FC = () => {
  const { t } = useTranslation();
  const counts = useAtomValue(taskCountsAtom);
  const limit = useOverallSpeedLimit();
  const [limitAt, setLimitAt] = useState<HTMLElement | null>(null);
  const whenDone = useWhenDone();
  const away = useAway();
  const settings = useAtomValue(settingsAtom);
  // Away changes nothing when the overall limit stays as usual.
  const awayLimit = settings.awayMode !== 'same' && away?.away;
  const shownLimit = !awayLimit ? limit.value : settings.awayMode === 'fixed' ? settings.awayLimitKbps : null;
  const [whenDoneAt, setWhenDoneAt] = useState<HTMLElement | null>(null);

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
        <FooterButton onClick={(e) => setLimitAt(e.currentTarget)}>
          {t('downloads.statistics.currentSpeed')}: <strong>{formatSpeed(counts.speed)}</strong>
          {shownLimit !== null && (
            <Box component="span" sx={{ color: 'text.secondary' }}>
              {' · '}
              {t('downloads.limit', { speed: formatSpeed(shownLimit * 1024) })}
            </Box>
          )}
          {awayLimit && (
            <Box component="span" sx={{ color: 'text.secondary' }}>
              {' · '}
              {t('downloads.statistics.awayMode')}
            </Box>
          )}
        </FooterButton>
      </Box>
      <SpeedLimitPopover
        open={limitAt !== null}
        anchorEl={limitAt}
        onClose={() => setLimitAt(null)}
        anchorOrigin={{ vertical: 'top', horizontal: 'left' }}
        transformOrigin={{ vertical: 'bottom', horizontal: 'left' }}
        label={t('settings.speedLimit')}
        {...limit}
      >
        {away?.supported && (
          <>
            <Typography variant="subtitle2" sx={{ mt: 1 }}>
              {t('settings.away.title')}
            </Typography>
            <AwayLimitField />
          </>
        )}
      </SpeedLimitPopover>

      {/* Right side - app info */}
      <Box sx={{ display: 'flex', gap: 2, alignItems: 'center' }}>
        {whenDone && (
          <FooterButton onClick={(e) => setWhenDoneAt(e.currentTarget)}>
            {t('whenDone.label')}:{' '}
            {whenDone.action === 'nothing' ? (
              <Box component="span" sx={{ color: 'text.secondary' }}>
                {t('whenDone.actions.nothing')}
              </Box>
            ) : (
              <strong>{t(`whenDone.actions.${whenDone.action}`)}</strong>
            )}
          </FooterButton>
        )}
        <WhenDoneMenu anchorEl={whenDoneAt} onClose={() => setWhenDoneAt(null)} />
        <Tooltip title={t('mini.title')}>
          <IconButton onClick={() => backend.app.toggleMiniWindow().catch((e) => console.warn('[mini window]', e.message))} sx={{ p: '2px' }}>
            <MiniWindowIcon sx={{ fontSize: 16 }} />
          </IconButton>
        </Tooltip>
        <Typography variant="caption" color="text.secondary">
          Zoo Downloader v{version}
        </Typography>
      </Box>
    </Box>
  );
};

export default Footer;
