// Finished downloads whose categories changed by hand stay where they are unless the user moves
// them: ask once for every batch of such changes.
import { useState } from 'react';
import { Button, Dialog, DialogActions, DialogContent, DialogContentText, DialogTitle } from '@mui/material';
import { atom, useAtom, useAtomValue, useSetAtom } from 'jotai';
import { useTranslation } from 'react-i18next';
import { backend, type TaskId } from '../backend';
import { tasksByIdAtom, upsertTaskAtom } from '../stores/downloadStore';
import DialogError from './DialogError';

/** Finished downloads that could move, with the folder they would move to. */
export const relocationsAtom = atom<Array<{ id: TaskId; dir: string }>>([]);

export default function RelocatePrompt() {
  const { t } = useTranslation();
  const [pending, setPending] = useAtom(relocationsAtom);
  const tasks = useAtomValue(tasksByIdAtom);
  const upsert = useSetAtom(upsertTaskAtom);
  const [error, setError] = useState<string | null>(null);
  if (pending.length === 0) return null;

  const close = () => {
    setPending([]);
    setError(null);
  };
  const move = async () => {
    try {
      for (const { id } of pending) upsert(await backend.downloads.relocate(id));
      close();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const [first] = pending;
  const message =
    pending.length === 1
      ? t('downloads.relocate.one', { name: tasks[first.id]?.name ?? '', dir: first.dir })
      : t('downloads.relocate.many', { count: pending.length });

  return (
    <Dialog open onClose={close} maxWidth="sm" fullWidth>
      <DialogTitle>{t('downloads.relocate.title')}</DialogTitle>
      <DialogContent>
        <DialogContentText sx={{ wordBreak: 'break-all' }}>{message}</DialogContentText>
      </DialogContent>
      <DialogActions>
        <DialogError error={error} />
        <Button color="inherit" onClick={close}>
          {t('downloads.relocate.keep')}
        </Button>
        <Button variant="contained" autoFocus onClick={move}>
          {t('downloads.relocate.move')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
