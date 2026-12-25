// How the download table is laid out: which columns show, their order and widths, and what it
// is sorted by (nothing: queue order). This window's own business, so it is kept in localStorage.
import { atom } from 'jotai';
import { selectAtom } from 'jotai/utils';

export const COLUMNS = ['filename', 'fileSize', 'progress', 'currentSpeed', 'status', 'actions', 'createdAt', 'timeRemaining'] as const;
export type ColumnKey = (typeof COLUMNS)[number];
/** The buttons are not a value to sort by. */
export type SortKey = Exclude<ColumnKey, 'actions'>;
export interface Sort {
  key: SortKey;
  direction: 'asc' | 'desc';
}

export interface ColumnLayout {
  order: ColumnKey[];
  hidden: ColumnKey[];
  widths: Record<ColumnKey, number>;
  sort: Sort | null;
}

export const MIN_COLUMN_WIDTH = 50;

export const DEFAULT_LAYOUT: ColumnLayout = {
  order: [...COLUMNS],
  hidden: [],
  widths: { filename: 200, fileSize: 100, progress: 180, currentSpeed: 110, status: 120, actions: 150, createdAt: 130, timeRemaining: 120 },
  sort: null,
};

/** The first click on a header: names from A, but the biggest, fastest and newest first. */
const FIRST_DIRECTION: Record<SortKey, Sort['direction']> = {
  filename: 'asc',
  fileSize: 'desc',
  progress: 'desc',
  currentSpeed: 'desc',
  status: 'asc',
  createdAt: 'desc',
  timeRemaining: 'asc',
};

const isColumn = (key: unknown): key is ColumnKey => COLUMNS.includes(key as ColumnKey);

/** A saved layout, made whole: unknown columns dropped, new ones added, the name always shown. */
export function restoreLayout(saved: unknown): ColumnLayout {
  const s = (typeof saved === 'object' && saved !== null ? saved : {}) as Partial<ColumnLayout>;
  const known = (list: unknown): ColumnKey[] => (Array.isArray(list) ? [...new Set(list.filter(isColumn))] : []);
  const order = known(s.order);
  const widths = { ...DEFAULT_LAYOUT.widths };
  for (const key of COLUMNS) {
    const width = s.widths?.[key];
    if (typeof width === 'number' && width >= MIN_COLUMN_WIDTH) widths[key] = width;
  }
  const sort = s.sort;
  return {
    order: [...order, ...COLUMNS.filter((key) => !order.includes(key))],
    hidden: known(s.hidden).filter((key) => key !== 'filename'),
    widths,
    sort:
      sort && isColumn(sort.key) && (sort.key as ColumnKey) !== 'actions' && (sort.direction === 'asc' || sort.direction === 'desc')
        ? { key: sort.key, direction: sort.direction }
        : null,
  };
}

/** Clicking a header: its first direction, the other one, then queue order again. */
export function nextSort(sort: Sort | null, key: SortKey): Sort | null {
  const first = FIRST_DIRECTION[key];
  if (sort?.key !== key) return { key, direction: first };
  return sort.direction === first ? { key, direction: first === 'asc' ? 'desc' : 'asc' } : null;
}

/** Put `key` in `target`'s place. */
export function moveColumn(order: ColumnKey[], key: ColumnKey, target: ColumnKey): ColumnKey[] {
  const to = order.indexOf(target);
  if (to < 0 || !order.includes(key)) return order;
  const next = order.filter((k) => k !== key);
  next.splice(to, 0, key);
  return next;
}

const STORAGE_KEY = 'zoo.columns';
function load(): ColumnLayout {
  try {
    return restoreLayout(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null'));
  } catch {
    return DEFAULT_LAYOUT;
  }
}

const layoutAtom = atom<ColumnLayout>(load());

/** The table's layout; writing changes the given parts and remembers them. */
export const columnLayoutAtom = atom(
  (get) => get(layoutAtom),
  (get, set, patch: Partial<ColumnLayout>) => {
    const next = { ...get(layoutAtom), ...patch };
    set(layoutAtom, next);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Not remembered; fine.
    }
  },
);

const sameItems = <T>(a: readonly T[], b: readonly T[]) => a.length === b.length && a.every((x, i) => x === b[i]);
/** The columns to show, in order. */
export const visibleColumnsAtom = selectAtom(layoutAtom, ({ order, hidden }) => order.filter((key) => !hidden.includes(key)), sameItems);
export const sortAtom = selectAtom(layoutAtom, ({ sort }) => sort);
