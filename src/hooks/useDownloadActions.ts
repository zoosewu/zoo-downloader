// Download commands that also update the store with what the backend returns,
// so the UI reflects the change without waiting for the event.
import { useMemo } from 'react';
import { useSetAtom } from 'jotai';
import { backend, BackendError, type Task, type TaskId } from '../backend';
import { noTrashAtom } from '../components/PermanentDeletePrompt';
import { applyEventAtom, mergeSnapshotAtom, moveLocallyAtom, upsertTaskAtom } from '../stores/downloadStore';
import { selectAfterRemovingAtom } from '../stores/viewStore';

export function useDownloadActions() {
  const upsert = useSetAtom(upsertTaskAtom);
  const apply = useSetAtom(applyEventAtom);
  const moveLocally = useSetAtom(moveLocallyAtom);
  const mergeSnapshot = useSetAtom(mergeSnapshotAtom);
  const setNoTrash = useSetAtom(noTrashAtom);
  const selectAfterRemoving = useSetAtom(selectAfterRemovingAtom);

  return useMemo(() => {
    const one = async (request: Promise<Task>) => upsert(await request);
    const many = async (request: Promise<Task[]>) => (await request).forEach(upsert);
    const removed = (id: TaskId) => apply({ type: 'removed', data: id });
    /**
     * `deleteFile`: a finished download's file goes too (to the recycle bin unless the settings
     * or `permanent` say otherwise). Without a recycle bin, the user is asked first.
     */
    const remove = async (id: TaskId, deleteFile = false, permanent = false) => {
      try {
        await backend.downloads.remove(id, deleteFile, permanent);
        removed(id);
      } catch (e) {
        if (!(e instanceof BackendError && e.code === 'noTrash')) throw e;
        setNoTrash((all) => (all.includes(id) ? all : [...all, id]));
      }
    };

    return {
      pause: (id: TaskId) => one(backend.downloads.pause(id)),
      resume: (id: TaskId) => one(backend.downloads.resume(id)),
      cancel: (id: TaskId) => one(backend.downloads.cancel(id)),
      retry: (id: TaskId) => one(backend.downloads.retry(id)),
      restart: (id: TaskId) => one(backend.downloads.restart(id)),
      /** Open a finished download with its default app. */
      openFile: (id: TaskId) => backend.downloads.openFile(id),
      /** Show a finished download in its folder. */
      openFolder: (id: TaskId) => backend.downloads.showInFolder(id),
      remove,
      /** Remove these, with the finished ones' files if `withFiles`; the selection moves on to the next row. */
      removeAll: async (tasks: Task[], withFiles = false) => {
        selectAfterRemoving(tasks.map((task) => task.id));
        await Promise.all(tasks.map((task) => remove(task.id, withFiles && task.state === 'completed')));
      },
      /** Finished downloads whose file is gone. */
      removeMissing: async () => (await backend.downloads.removeMissing()).forEach(removed),
      /** Shown at once (a dropped row stays where it was dropped); undone from the backend's list if refused. */
      move: async (id: TaskId, before: TaskId | null) => {
        moveLocally(id, before);
        try {
          await one(backend.downloads.move(id, before));
        } catch (e) {
          mergeSnapshot(await backend.downloads.list());
          throw e;
        }
      },
      pauseAll: () => many(backend.downloads.pauseAll()),
      resumeAll: () => many(backend.downloads.resumeAll()),
      clearFinished: async () => (await backend.downloads.clearFinished()).forEach(removed),
    };
  }, [upsert, apply, moveLocally, mergeSnapshot, setNoTrash, selectAfterRemoving]);
}
