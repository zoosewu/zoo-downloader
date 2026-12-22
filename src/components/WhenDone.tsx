// "When done": the menu that picks what happens once every download is done, and the countdown
// before it happens.
import React from 'react';
import { Button, Dialog, DialogActions, DialogContent, DialogContentText, DialogTitle, Menu, MenuItem } from '@mui/material';
import { Check as CheckIcon } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';
import { backend, type WhenDone } from '../backend';
import { useWhenDone } from '../hooks/useWhenDone';
import { useNow } from '../hooks/useNow';

const warn = (error: Error) => console.warn('[when done]', error.message);

/** The menu, opened from `anchorEl`. */
export const WhenDoneMenu: React.FC<{ anchorEl: HTMLElement | null; onClose: () => void }> = ({ anchorEl, onClose }) => {
  const { t } = useTranslation();
  const status = useWhenDone();
  const choose = (action: WhenDone) => () => {
    onClose();
    backend.whenDone.set(action).catch(warn);
  };
  return (
    <Menu
      open={anchorEl !== null && status !== null}
      anchorEl={anchorEl}
      onClose={onClose}
      anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
      transformOrigin={{ vertical: 'bottom', horizontal: 'right' }}
    >
      {status?.available.map((action) => (
        <MenuItem key={action} selected={status.action === action} onClick={choose(action)} dense>
          <CheckIcon fontSize="small" sx={{ mr: 1, visibility: status.action === action ? 'visible' : 'hidden' }} />
          {t(`whenDone.actions.${action}`)}
        </MenuItem>
      ))}
    </Menu>
  );
};

/** Every download is done: count down, with a way out. */
export const WhenDoneCountdown: React.FC = () => {
  const { t } = useTranslation();
  const countdown = useWhenDone()?.countdown ?? null;
  const now = useNow(countdown !== null);
  if (!countdown) return null;
  const seconds = Math.max(0, Math.ceil((countdown.deadline - now) / 1000));
  const cancel = () => backend.whenDone.cancel().catch(warn);
  return (
    <Dialog open onClose={cancel} maxWidth="xs" fullWidth>
      <DialogTitle>{t('whenDone.title')}</DialogTitle>
      <DialogContent>
        <DialogContentText>
          {t('whenDone.countdown', { seconds, action: t(`whenDone.actions.${countdown.action}`) })}
        </DialogContentText>
      </DialogContent>
      <DialogActions>
        <Button onClick={() => backend.whenDone.runNow().catch(warn)}>{t('whenDone.runNow')}</Button>
        <Button variant="contained" autoFocus onClick={cancel}>
          {t('common.cancel')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};
