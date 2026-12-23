// Right-click menu of the selected downloads. Each action goes to the selected downloads whose
// state allows it, and shows only when at least one does. Choosing categories by hand stops the
// category rules from changing those downloads.
import React, { useState } from 'react';
import {
  Checkbox,
  Divider,
  FormControlLabel,
  ListItemIcon,
  ListItemText,
  Menu,
  MenuItem,
  Typography,
} from '@mui/material';
import { ChevronRight as SubmenuIcon } from '@mui/icons-material';
import { useAtomValue, useSetAtom } from 'jotai';
import { useTranslation } from 'react-i18next';
import { save } from '@tauri-apps/plugin-dialog';
import { backend, type Task, type TaskId } from '../backend';
import { tasksByIdAtom, upsertTaskAtom } from '../stores/downloadStore';
import { useCategories } from '../hooks/useCategories';
import { useDownloadActions } from '../hooks/useDownloadActions';
import { actionsFor, canRefreshLink, canRestart, type Action } from '../utils/taskActions';
import DeleteFilesDialog from './DeleteFilesDialog';
import { SpeedLimitPopover } from './SpeedLimit';
import { useAway } from '../hooks/useAway';
import { relocationsAtom } from './RelocatePrompt';

export interface MenuAnchor {
  x: number;
  y: number;
}

const TaskMenu: React.FC<{ anchor: MenuAnchor; ids: TaskId[]; onClose: () => void; onError?: (message: string) => void }> = ({
  anchor,
  ids,
  onClose,
  onError,
}) => {
  const { t } = useTranslation();
  const byId = useAtomValue(tasksByIdAtom);
  const upsert = useSetAtom(upsertTaskAtom);
  const setRelocations = useSetAtom(relocationsAtom);
  const actions = useDownloadActions();
  const { categories } = useCategories();
  const [categoriesAt, setCategoriesAt] = useState<HTMLElement | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [limiting, setLimiting] = useState(false);

  const tasks = ids.map((id) => byId[id]).filter((task): task is Task => task !== undefined);
  if (tasks.length === 0) return null;

  const fail = (e: unknown) => onError?.(e instanceof Error ? e.message : String(e));
  /** Close the menu, then do `work` for each of `on`. */
  const run = (on: Task[], work: (task: Task) => Promise<unknown>) => () => {
    onClose();
    Promise.all(on.map(work)).catch(fail);
  };
  const can = (action: Action) => tasks.filter((task) => actionsFor(task.state).includes(action));
  const pausable = can('pause');
  const resumable = can('resume');
  const retryable = can('retry');
  const restartable = tasks.filter((task) => canRestart(task.state));
  const finished = tasks.filter((task) => task.state === 'completed');
  const only = tasks.length === 1 ? tasks[0] : null;
  const refreshable = only !== null && canRefreshLink(only);

  const toggleCategory = (id: string) => {
    // On for all unless every one already has it.
    const on = !tasks.every((task) => task.tags.includes(id));
    Promise.all(
      tasks.map(async (task) => {
        const changed = await backend.downloads.setTags(task.id, on ? [...new Set([...task.tags, id])] : task.tags.filter((tag) => tag !== id));
        upsert(changed);
        // Unfinished ones already moved; a finished file moves only if the user says so.
        const dir = changed.state === 'completed' ? await backend.downloads.relocation(task.id) : null;
        return dir === null ? [] : [{ id: task.id, dir }];
      }),
    )
      .then((moves) => {
        const next = moves.flat();
        if (next.length === 0) return;
        // The question replaces the menu: it would otherwise stay open behind the dialog.
        onClose();
        setRelocations((all) => [...all.filter((m) => !next.some((n) => n.id === m.id)), ...next]);
      })
      .catch(fail);
  };

  // In KB/s; the selection's common limit, none when they differ.
  const kbps = (task: Task) => (task.speedLimit === null ? null : Math.round(task.speedLimit / 1024));
  const limits = new Set(tasks.map(kbps));
  const liftWhenAway = tasks.every((task) => task.unlimitedWhenAway);
  const setLimit = (value: number | null, lift = liftWhenAway) =>
    Promise.all(
      tasks.map((task) => backend.downloads.setSpeedLimit(task.id, value === null ? null : value * 1024, lift).then(upsert)),
    ).catch(fail);
  const limit = limits.size === 1 ? [...limits][0] : null;
  const awaySupported = useAway()?.supported ?? false;

  const exportList = async () => {
    onClose();
    const path = await save({
      defaultPath: 'downloads.json',
      filters: [
        { name: t('downloads.menu.exportJson'), extensions: ['json'] },
        { name: t('downloads.menu.exportText'), extensions: ['txt'] },
      ],
    });
    if (path) await backend.downloads.export(tasks.map((task) => task.id), path);
  };

  const item = (label: string, onClick: () => void) => (
    <MenuItem key={label} onClick={onClick}>
      {label}
    </MenuItem>
  );

  return (
    <>
      <Menu
        open={!confirming && !limiting}
        onClose={onClose}
        anchorReference="anchorPosition"
        anchorPosition={{ top: anchor.y, left: anchor.x }}
        slotProps={{ list: { dense: true } }}
      >
        {resumable.length > 0 && item(t('downloads.actions.resume'), run(resumable, (task) => actions.resume(task.id)))}
        {pausable.length > 0 && item(t('downloads.actions.pause'), run(pausable, (task) => actions.pause(task.id)))}
        {retryable.length > 0 && item(t('downloads.actions.retry'), run(retryable, (task) => actions.retry(task.id)))}
        {restartable.length > 0 && item(t('downloads.menu.restart'), run(restartable, (task) => actions.restart(task.id)))}
        {refreshable && item(t('downloads.menu.refreshLink'), run([only], (task) => backend.downloads.refreshLink(task.id)))}
        {(resumable.length > 0 || pausable.length > 0 || retryable.length > 0 || restartable.length > 0) && <Divider />}

        {only?.state === 'completed' && item(t('downloads.actions.openFile'), run([only], (task) => backend.downloads.openFile(task.id)))}
        {only?.state === 'completed' && item(t('downloads.actions.openFolder'), run([only], (task) => backend.downloads.showInFolder(task.id)))}
        {item(t('downloads.actions.copyUrl'), () => {
          onClose();
          backend.clipboard.copy(tasks.map((task) => task.url).join('\n')).catch(fail);
        })}
        {item(t('downloads.menu.export'), () => exportList().catch(fail))}
        {item(t('downloads.menu.speedLimit'), () => setLimiting(true))}
        {categories.length > 0 && (
          <MenuItem onClick={(e) => setCategoriesAt(e.currentTarget)}>
            <ListItemText>{t('downloads.menu.categories')}</ListItemText>
            <SubmenuIcon fontSize="small" sx={{ ml: 2, color: 'text.secondary' }} />
          </MenuItem>
        )}
        <Divider />

        {item(t('downloads.actions.remove'), run(tasks, (task) => actions.remove(task.id)))}
        {finished.length > 0 && item(t('downloads.menu.removeWithFile'), () => setConfirming(true))}
      </Menu>

      <Menu
        open={categoriesAt !== null && !confirming}
        anchorEl={categoriesAt}
        onClose={() => setCategoriesAt(null)}
        anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
        slotProps={{ list: { dense: true } }}
      >
        {categories.map((c) => {
          const all = tasks.every((task) => task.tags.includes(c.id));
          const some = !all && tasks.some((task) => task.tags.includes(c.id));
          return (
            <MenuItem key={c.id} onClick={() => toggleCategory(c.id)} sx={{ py: 0 }}>
              <ListItemIcon>
                <Checkbox edge="start" checked={all} indeterminate={some} tabIndex={-1} disableRipple sx={{ p: 0.5 }} />
              </ListItemIcon>
              <ListItemText>{c.name}</ListItemText>
            </MenuItem>
          );
        })}
      </Menu>

      <SpeedLimitPopover
        open={limiting}
        onClose={onClose}
        anchorReference="anchorPosition"
        anchorPosition={{ top: anchor.y, left: anchor.x }}
        label={t(only ? 'downloads.speedLimitOne' : 'downloads.speedLimitEach')}
        value={limit}
        remembered={tasks.map(kbps).find((k) => k !== null)}
        onChange={(value) => setLimit(value)}
      >
        {awaySupported && limit !== null && (
          <FormControlLabel
            control={<Checkbox size="small" checked={liftWhenAway} onChange={(e) => setLimit(limit, e.target.checked)} />}
            label={<Typography variant="body2">{t('downloads.unlimitedWhenAway')}</Typography>}
          />
        )}
      </SpeedLimitPopover>

      <DeleteFilesDialog
        open={confirming}
        count={finished.length}
        onConfirm={run(tasks, (task) => actions.remove(task.id, task.state === 'completed'))}
        onClose={onClose}
      />
    </>
  );
};

export default TaskMenu;
