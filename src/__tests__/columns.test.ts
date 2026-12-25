/** The download table's layout and its sorting. */
import { describe, test, expect } from 'vitest';
import { createStore } from 'jotai';
import { COLUMNS, DEFAULT_LAYOUT, columnLayoutAtom, moveColumn, nextSort, restoreLayout, visibleColumnsAtom } from '../stores/columnsStore';
import { applyEvent, tasksByIdAtom } from '../stores/downloadStore';
import { viewAtom, visibleTaskIdsAtom } from '../stores/viewStore';
import { sortTasks } from '../utils/sortTasks';
import type { Task } from '../backend';

const task = (id: string, order: number, more: Partial<Task> = {}) =>
  ({
    id, name: id, order, finalPath: null, state: 'queued', phase: null, error: null, downloaded: 0, total: 1000, speed: 0,
    createdAt: '2026-01-01T00:00:00Z', nextRetryAt: null, rev: 1, tags: [], ...more,
  }) as Task;
const ids = (tasks: Task[]) => tasks.map((t) => t.id);

describe('layout', () => {
  test('a saved layout is made whole', () => {
    expect(restoreLayout(null)).toEqual(DEFAULT_LAYOUT);
    const restored = restoreLayout({
      order: ['status', 'gone', 'filename', 'status'],
      hidden: ['filename', 'actions'],
      widths: { filename: 300, status: 3 },
      sort: { key: 'actions', direction: 'asc' },
    });
    expect(restored.order.slice(0, 2)).toEqual(['status', 'filename']);
    expect([...restored.order].sort()).toEqual([...COLUMNS].sort());
    expect(restored.hidden).toEqual(['actions']);
    expect(restored.widths).toMatchObject({ filename: 300, status: DEFAULT_LAYOUT.widths.status });
    expect(restored.sort).toBeNull();
  });

  test('a moved column takes the other one\'s place', () => {
    expect(moveColumn(['filename', 'fileSize', 'progress'], 'filename', 'progress')).toEqual(['fileSize', 'progress', 'filename']);
    expect(moveColumn(['filename', 'fileSize', 'progress'], 'progress', 'filename')).toEqual(['progress', 'filename', 'fileSize']);
  });

  test('hidden columns leave the table; the rest keep their order', () => {
    const store = createStore();
    store.set(columnLayoutAtom, { hidden: ['actions', 'createdAt'] });
    expect(store.get(visibleColumnsAtom)).toEqual(COLUMNS.filter((c) => c !== 'actions' && c !== 'createdAt'));
  });

  test('clicking a header: one way, the other way, queue order', () => {
    const first = nextSort(null, 'fileSize');
    expect(first).toEqual({ key: 'fileSize', direction: 'desc' });
    const second = nextSort(first, 'fileSize');
    expect(second).toEqual({ key: 'fileSize', direction: 'asc' });
    expect(nextSort(second, 'fileSize')).toBeNull();
    expect(nextSort(second, 'filename')).toEqual({ key: 'filename', direction: 'asc' });
  });
});

describe('sorting', () => {
  test('names compare their numbers', () => {
    expect(ids(sortTasks([task('b2', 1), task('b10', 2), task('A1', 3)], { key: 'filename', direction: 'asc' }))).toEqual(['A1', 'b2', 'b10']);
  });

  test('unknown values go last both ways; equal ones newest first', () => {
    const tasks = [task('none', 1, { total: null }), task('small', 2, { total: 1 }), task('big', 3, { total: 9 }), task('big2', 4, { total: 9 })];
    expect(ids(sortTasks(tasks, { key: 'fileSize', direction: 'asc' }))).toEqual(['small', 'big2', 'big', 'none']);
    expect(ids(sortTasks(tasks, { key: 'fileSize', direction: 'desc' }))).toEqual(['big2', 'big', 'small', 'none']);
  });

  test('status: running first, a coming retry with the waiting ones', () => {
    const tasks = [
      task('done', 1, { state: 'completed' }),
      task('retry', 2, { state: 'failed', nextRetryAt: '2026-01-01T00:01:00Z' }),
      task('paused', 3, { state: 'paused' }),
      task('running', 4, { state: 'running' }),
    ];
    expect(ids(sortTasks(tasks, { key: 'status', direction: 'asc' }))).toEqual(['running', 'retry', 'paused', 'done']);
  });

  test('the table follows the sort, and progress that changes no order leaves its list alone', () => {
    const store = createStore();
    store.set(viewAtom, 'all');
    store.set(tasksByIdAtom, {
      a: task('a', 1, { state: 'running', downloaded: 100 }),
      b: task('b', 2, { state: 'running', downloaded: 500 }),
    });
    store.set(columnLayoutAtom, { sort: null });
    expect(store.get(visibleTaskIdsAtom)).toEqual(['b', 'a']);
    store.set(columnLayoutAtom, { sort: { key: 'progress', direction: 'asc' } });
    const before = store.get(visibleTaskIdsAtom);
    expect(before).toEqual(['a', 'b']);
    const tick = (downloaded: number) =>
      store.set(tasksByIdAtom, applyEvent(store.get(tasksByIdAtom), { type: 'progress', data: [{ id: 'a', downloaded, total: 1000, speed: 1 }] }));
    tick(200);
    expect(store.get(visibleTaskIdsAtom)).toBe(before);
    tick(600);
    expect(store.get(visibleTaskIdsAtom)).toEqual(['b', 'a']);
  });
});
