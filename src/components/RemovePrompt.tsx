// Asks before downloads are removed together with their files. Opened from a row's button, the
// row menu and Shift+Delete by setting `removingAtom`; mounted once.
import { useState } from 'react';
import { Button, Checkbox, Dialog, DialogActions, DialogContent, DialogTitle, FormControlLabel } from '@mui/material';
import { atom, useAtom, useAtomValue } from 'jotai';
import { useTranslation } from 'react-i18next';
import type { Task, TaskId } from '../backend';
import { useDownloadActions } from '../hooks/useDownloadActions';
import { tasksByIdAtom } from '../stores/downloadStore';
import { settingsAtom } from '../stores/settingsStore';

/** The downloads asked about; empty when nothing is. */
export const removingAtom = atom<TaskId[]>([]);

export default function RemovePrompt({ onError }: { onError?: (message: string) => void }) {
  const [ids, setIds] = useAtom(removingAtom);
  return ids.length > 0 ? <Prompt ids={ids} onClose={() => setIds([])} onError={onError} /> : null;
}

function Prompt({ ids, onClose, onError }: { ids: TaskId[]; onClose: () => void; onError?: (message: string) => void }) {
  const { t } = useTranslation();
  const byId = useAtomValue(tasksByIdAtom);
  const { deleteToTrash } = useAtomValue(settingsAtom);
  const actions = useDownloadActions();
  const [withFiles, setWithFiles] = useState(true);
  const tasks = ids.map((id) => byId[id]).filter((task): task is Task => task !== undefined);
  const finished = tasks.filter((task) => task.state === 'completed').length;

  return (
    <Dialog open onClose={onClose}>
      <DialogTitle>{t('downloads.remove.title', { count: tasks.length })}</DialogTitle>
      {finished > 0 && (
        <DialogContent>
          <FormControlLabel
            control={<Checkbox checked={withFiles} onChange={(e) => setWithFiles(e.target.checked)} />}
            label={t(deleteToTrash ? 'downloads.remove.withFiles' : 'downloads.remove.withFilesPermanent', { count: finished })}
          />
        </DialogContent>
      )}
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          {t('common.cancel')}
        </Button>
        <Button
          color="error"
          variant="contained"
          autoFocus
          onClick={() => {
            onClose();
            actions.removeAll(tasks, withFiles).catch((e) => onError?.(e.message));
          }}
        >
          {t('downloads.actions.remove')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
