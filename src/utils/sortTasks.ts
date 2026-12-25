// The order of the download table when it is sorted by a column.
import type { Task } from '../backend';
import type { Sort, SortKey } from '../stores/columnsStore';
import { calculateRemainingTime, displayName, progressPercent } from './downloadCalculations';

/** What needs attention first: running, then waiting, stopped, and done. */
const STATUS_ORDER = ['running', 'queued', 'scheduled', 'paused', 'failed', 'completed', 'cancelled'];

/** What a column sorts by; `null` (shown as "--") goes last in both directions. */
function valueOf(task: Task, key: SortKey): string | number | null {
  switch (key) {
    case 'filename':
      return displayName(task);
    case 'fileSize':
      return task.total;
    case 'progress':
      return progressPercent(task);
    case 'currentSpeed':
      return task.state === 'running' && task.speed > 0 ? task.speed : null;
    case 'status':
      // A failed one that will retry by itself shows as waiting.
      return STATUS_ORDER.indexOf(task.state === 'failed' && task.nextRetryAt ? 'scheduled' : task.state);
    case 'createdAt':
      return Date.parse(task.createdAt);
    case 'timeRemaining':
      return calculateRemainingTime(task);
  }
}

const names = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/** Sorted; equal ones newest first, as the unsorted table has them. */
export function sortTasks(tasks: Task[], { key, direction }: Sort): Task[] {
  const sign = direction === 'asc' ? 1 : -1;
  return tasks
    .map((task) => ({ task, value: valueOf(task, key) }))
    .sort((a, b) => {
      if (a.value !== b.value) {
        if (a.value === null) return 1;
        if (b.value === null) return -1;
        const by =
          typeof a.value === 'string' && typeof b.value === 'string' ? names.compare(a.value, b.value) : Number(a.value) - Number(b.value);
        if (by !== 0) return by * sign;
      }
      return b.task.order - a.task.order;
    })
    .map(({ task }) => task);
}
