// Queue controls: resume all, pause all, and a clear menu (finished downloads, or those whose file is gone).
import React from 'react';
import { Button, Menu, MenuItem } from '@mui/material';
import PauseIcon from '@mui/icons-material/PauseCircle';
import PlayIcon from '@mui/icons-material/PlayCircle';
import ClearIcon from '@mui/icons-material/DeleteSweep';
import MoreIcon from '@mui/icons-material/ArrowDropDown';
import { useTranslation } from 'react-i18next';
import { useAtomValue } from 'jotai';
import { useDownloadActions } from '../hooks/useDownloadActions';
import { viewCountsAtom } from '../stores/viewStore';

interface QueueControlsProps {
  onControlError?: (error: string) => void;
}

const QueueControls: React.FC<QueueControlsProps> = ({ onControlError }) => {
  const { t } = useTranslation();
  // Counts without the speed: a progress tick must not re-render the toolbar.
  const counts = useAtomValue(viewCountsAtom);
  const activeCount = counts.running + counts.waiting;
  const pausedCount = counts.paused + counts.failed;
  const completedCount = counts.completed + counts.cancelled;
  const actions = useDownloadActions();
  const [loading, setLoading] = React.useState<string | null>(null);
  const [clearMenu, setClearMenu] = React.useState<HTMLElement | null>(null);

  const run = (name: string, action: () => Promise<void>) => async () => {
    setClearMenu(null);
    setLoading(name);
    try {
      await action();
    } catch (error) {
      onControlError?.(error instanceof Error ? error.message : String(error));
    } finally {
      setLoading(null);
    }
  };

  const handlePauseAll = run('pause', actions.pauseAll);
  const handleResumeAll = run('resume', actions.resumeAll);
  const handleClearCompleted = run('clear', actions.clearFinished);
  const handleRemoveMissing = run('clear', actions.removeMissing);

  // Counts live in the sidebar and the status bar; the toolbar only enables what can run.
  return (
    <>
      <Button
        color="inherit"
        startIcon={<PlayIcon fontSize="small" />}
        onClick={handleResumeAll}
        disabled={pausedCount === 0 || loading !== null}
      >
        {t('downloads.actions.resumeAll')}
      </Button>
        <Button
          color="inherit"
          startIcon={<PauseIcon fontSize="small" />}
          onClick={handlePauseAll}
          disabled={activeCount === 0 || loading !== null}
        >
          {t('downloads.actions.pauseAll')}
        </Button>
        <Button
          color="inherit"
          startIcon={<ClearIcon fontSize="small" />}
          endIcon={<MoreIcon fontSize="small" />}
          onClick={(e) => setClearMenu(e.currentTarget)}
          disabled={completedCount === 0 || loading !== null}
          aria-haspopup="menu"
        >
          {t('downloads.actions.clear')}
        </Button>
        <Menu anchorEl={clearMenu} open={clearMenu !== null} onClose={() => setClearMenu(null)}>
          <MenuItem onClick={handleClearCompleted}>{t('downloads.actions.clearCompleted')}</MenuItem>
          <MenuItem onClick={handleRemoveMissing}>{t('downloads.actions.removeMissing')}</MenuItem>
        </Menu>
    </>
  );
};

export default QueueControls;
