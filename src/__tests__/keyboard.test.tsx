/** The download table without a mouse: moving, selecting and acting on downloads. */
import { beforeAll, beforeEach, describe, expect, test, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { Provider, createStore } from 'jotai';
import { mockInvoke } from './setup';
import DownloadTable from '../components/DownloadTable';
import RemovePrompt from '../components/RemovePrompt';
import { selectionAtom, tasksByIdAtom } from '../stores/downloadStore';
import { viewAtom } from '../stores/viewStore';
import type { Task, TaskState } from '../backend';
import i18n from '../i18n';

const task = (id: string, order: number, state: TaskState): Task => ({
  id, url: `https://a.example/${id}`, name: `${id}.bin`, customName: false, dir: '/tmp', headers: [], finalPath: null, state,
  phase: null, error: null, downloaded: 0, total: null, speed: 0, createdAt: '2026-12-25T00:00:00Z', startedAt: null, finishedAt: null,
  scheduledAt: null, retryCount: 0, nextRetryAt: null, rev: 1, order, tags: [], customTags: false, module: null, note: '', pageUrl: null,
  speedLimit: null, unlimitedWhenAway: false,
});

/** Shown newest first: d (failed), c (completed), b (paused), a (running). */
function show() {
  const store = createStore();
  store.set(viewAtom, 'all');
  store.set(tasksByIdAtom, {
    a: task('a', 1, 'running'),
    b: task('b', 2, 'paused'),
    c: task('c', 3, 'completed'),
    d: task('d', 4, 'failed'),
  });
  render(
    <Provider store={store}>
      <DownloadTable />
      <RemovePrompt />
    </Provider>,
  );
  const row = (id: string) => document.querySelector<HTMLElement>(`[data-task-id="${id}"]`)!;
  const on = () => (document.activeElement as HTMLElement).dataset.taskId;
  const press = (key: string, more: object = {}) => fireEvent.keyDown(document.activeElement!, { key, ...more });
  return { store, row, on, press, selected: () => store.get(selectionAtom).ids };
}
const calls = (command: string) => mockInvoke.mock.calls.filter(([c]) => c === command).map(([, args]) => args);

beforeAll(() => {
  vi.stubGlobal('CSS', { escape: (s: string) => s, supports: () => false });
  Element.prototype.scrollIntoView = () => {};
  return i18n.changeLanguage('zh-TW');
});
beforeEach(() => {
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (command: string, args: { id?: string }) =>
    command === 'downloads_pause' || command === 'downloads_resume' ? task(args.id!, 9, 'queued') : undefined,
  );
});

describe('download table by keyboard', () => {
  test('one row is a Tab stop, and it follows the keyboard', () => {
    const { row, on, press, selected } = show();
    expect(screen.getAllByRole('row').filter((r) => r.tabIndex === 0)).toEqual([row('d')]);
    act(() => row('d').focus());
    expect(selected()).toEqual([]);
    press('ArrowDown');
    expect([on(), selected()]).toEqual(['c', ['c']]);
    expect(row('c')).toHaveAttribute('aria-selected', 'true');
    expect(row('c').tabIndex).toBe(0);
    expect(row('d').tabIndex).toBe(-1);
    press('End');
    expect(on()).toBe('a');
    press('ArrowDown');
    expect(on()).toBe('a');
  });

  test('Shift selects a range; Ctrl only moves, and Ctrl+Space adds', () => {
    const { row, on, press, selected } = show();
    act(() => row('d').focus());
    press('ArrowDown', { shiftKey: true });
    expect(selected()).toEqual(['d', 'c']);
    press('ArrowDown', { shiftKey: true });
    expect(selected()).toEqual(['d', 'c', 'b']);
    press('Home');
    press('End', { ctrlKey: true });
    expect([on(), selected()]).toEqual(['a', ['d']]);
    press(' ', { ctrlKey: true });
    expect(selected()).toEqual(['d', 'a']);
  });

  test('Space pauses or resumes and Enter opens, on the row the keyboard is on', () => {
    const { row, press } = show();
    act(() => row('a').focus());
    press(' ');
    expect(calls('downloads_pause')).toEqual([{ id: 'a' }]);
    act(() => row('b').focus());
    press(' ');
    expect(calls('downloads_resume')).toEqual([{ id: 'b' }]);
    press('Enter');
    act(() => row('c').focus());
    press('Enter');
    expect(calls('downloads_open_file')).toEqual([{ id: 'c' }]);
  });

  test('Delete removes without the file and goes on to the next row', async () => {
    const { store, row, on, press, selected } = show();
    act(() => row('d').focus());
    press('ArrowDown');
    press('Delete');
    expect([on(), selected()]).toEqual(['b', ['b']]);
    await waitFor(() => expect(store.get(tasksByIdAtom).c).toBeUndefined());
    expect(calls('downloads_remove')).toEqual([{ id: 'c', deleteFile: false, permanent: false }]);
    expect(on()).toBe('b');
  });

  test('Shift+Delete asks about the files, ticked; Enter then removes both', async () => {
    const { store, row, on, press } = show();
    act(() => row('d').focus());
    press('a', { ctrlKey: true });
    press('Delete', { shiftKey: true });
    expect(screen.getByRole('dialog', { name: '移除 4 個下載？' })).toBeVisible();
    expect(screen.getByRole('checkbox', { name: /1 個已下載的檔案/ })).toBeChecked();
    expect(calls('downloads_remove')).toEqual([]);
    // Keys in the dialog are not the table's.
    press('Escape');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(store.get(selectionAtom).ids).toHaveLength(4);

    act(() => row('d').focus());
    press('Home');
    press('ArrowDown');
    press('Delete', { shiftKey: true });
    const confirm = screen.getByRole('button', { name: '移除' });
    expect(confirm).toHaveFocus();
    fireEvent.click(confirm);
    await waitFor(() => expect(store.get(tasksByIdAtom).c).toBeUndefined());
    expect(calls('downloads_remove')).toEqual([{ id: 'c', deleteFile: true, permanent: false }]);
    await waitFor(() => expect(on()).toBe('b'));
  });

  test('a row that leaves on its own selects no other', () => {
    const { store, row, press, selected } = show();
    act(() => row('d').focus());
    press('ArrowDown');
    const { c: _gone, ...rest } = store.get(tasksByIdAtom);
    act(() => store.set(tasksByIdAtom, rest));
    expect(selected()).toEqual([]);
    expect((document.activeElement as HTMLElement).dataset.taskId).toBeUndefined();
    press('Delete');
    expect(calls('downloads_remove')).toEqual([]);
  });
});
