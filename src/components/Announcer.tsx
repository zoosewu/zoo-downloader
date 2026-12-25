// Tells screen readers what happens to downloads while the user is elsewhere in the app: added,
// completed, failed. Nothing else (progress would never stop talking), and nothing on screen.
import { useEffect, useState } from 'react';
import { Box } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { backend, type DownloadEvent, type TaskId } from '../backend';
import { displayName } from '../utils/downloadCalculations';

/** Several at once (a batch added, many short files done) are one sentence. */
const TOGETHER_MS = 500;

export default function Announcer({ ready }: { ready: boolean }) {
  const { t } = useTranslation();
  const [said, setSaid] = useState({ text: '', n: 0 });

  useEffect(() => {
    if (!ready) return;
    let disposed = false;
    let stop: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Until the list is known, a task in an event may be an old one.
    let listed = false;
    const known = new Set<TaskId>();
    let added = 0;
    const completed: string[] = [];
    const failed: string[] = [];

    const say = () => {
      timer = undefined;
      const finished = (names: string[], key: string) =>
        names.length > 0 && t(names.length === 1 ? `announce.${key}` : `announce.${key}Many`, { name: names[0], count: names.length });
      const text = [added > 0 && t('announce.added', { count: added }), finished(completed, 'completed'), finished(failed, 'failed')]
        .filter(Boolean)
        .join(' ');
      added = completed.length = failed.length = 0;
      setSaid((last) => ({ text, n: last.n + 1 }));
    };
    const onEvent = (event: DownloadEvent) => {
      if (event.type === 'removed') known.delete(event.data);
      if (event.type !== 'upserted' && event.type !== 'finished') return;
      const task = event.data;
      if (event.type === 'finished') {
        if (task.state === 'completed') completed.push(displayName(task));
        else if (task.state === 'failed') failed.push(displayName(task));
        else return;
      } else {
        if (known.has(task.id)) return;
        known.add(task.id);
        if (!listed) return;
        added++;
      }
      timer ??= setTimeout(say, TOGETHER_MS);
    };

    backend.events
      .onDownloadEvent(onEvent)
      .then(async (unlisten) => {
        if (disposed) return unlisten();
        stop = unlisten;
        (await backend.downloads.list()).forEach((task) => known.add(task.id));
        listed = true;
      })
      .catch((e) => console.warn('[announcer]', e.message));
    return () => {
      disposed = true;
      stop?.();
      clearTimeout(timer);
    };
  }, [ready, t]);

  return (
    <Box role="status" sx={{ position: 'absolute', width: '1px', height: '1px', overflow: 'hidden', clipPath: 'inset(50%)', whiteSpace: 'nowrap' }}>
      {/* A new element each time, so the same sentence twice is read twice. */}
      <span key={said.n}>{said.text}</span>
    </Box>
  );
}
