// A drive without a recycle bin (a network share, a USB stick): ask before deleting for good.
import { Button, Dialog, DialogActions, DialogContent, DialogTitle } from '@mui/material';
import { atom, useAtom } from 'jotai';
import { useTranslation } from 'react-i18next';
import type { TaskId } from '../backend';
import { useDownloadActions } from '../hooks/useDownloadActions';

/** Downloads whose file could not go to the recycle bin; still in the list. */
export const noTrashAtom = atom<TaskId[]>([]);

export default function PermanentDeletePrompt() {
  const { t } = useTranslation();
  const [ids, setIds] = useAtom(noTrashAtom);
  const actions = useDownloadActions();
  if (ids.length === 0) return null;
  const close = () => setIds([]);
  const confirm = () => {
    close();
    ids.forEach((id) => actions.remove(id, true, true).catch((e) => console.error('delete:', e.message)));
  };
  return (
    <Dialog open onClose={close}>
      <DialogTitle>{t('downloads.noTrash.title')}</DialogTitle>
      <DialogContent>{t('downloads.noTrash.message', { count: ids.length })}</DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={close}>
          {t('common.cancel')}
        </Button>
        <Button color="error" variant="contained" onClick={confirm}>
          {t('downloads.noTrash.action')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
