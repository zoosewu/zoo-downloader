/** Speed limits: a download's own from its menu, the overall one from the status bar. */
import { beforeAll, beforeEach, describe, expect, test } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { Provider, createStore } from 'jotai';
import { mockInvoke } from './setup';
import TaskMenu from '../components/TaskMenu';
import Footer from '../components/Footer';
import { tasksByIdAtom } from '../stores/downloadStore';
import { settingsAtom } from '../stores/settingsStore';
import type { Task } from '../backend';
import i18n from '../i18n';

function task(id: string, speedLimit: number | null): Task {
  return {
    id, url: 'https://a.example/f.bin', name: 'f.bin', customName: false, dir: '/tmp', headers: [], finalPath: null,
    state: 'running', phase: null, error: null, downloaded: 0, total: null, speed: 0, createdAt: '2026-12-13T00:00:00Z',
    startedAt: null, finishedAt: null, scheduledAt: null, retryCount: 0, nextRetryAt: null, rev: 1, order: 1, tags: [],
    customTags: false, module: null, note: '', pageUrl: null, speedLimit, unlimitedWhenAway: false,
  };
}

/** Pick `option` in the dropdown inside `root`. */
function choose(root: HTMLElement, option: string) {
  fireEvent.mouseDown(within(root).getByRole('combobox'));
  fireEvent.click(screen.getByRole('option', { name: option }));
}

beforeAll(() => i18n.changeLanguage('zh-TW'));
beforeEach(() => {
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === 'downloads_set_speed_limit') return task(args.id as string, args.speedLimit as number | null);
    if (command === 'settings_update') return args.settings;
    if (command === 'categories_list') return [];
    return null;
  });
});

describe('speed limits', () => {
  test("each selected download gets its own limit", async () => {
    const store = createStore();
    store.set(tasksByIdAtom, { a: task('a', null), b: task('b', null) });
    render(
      <Provider store={store}>
        <TaskMenu anchor={{ x: 0, y: 0 }} ids={['a', 'b']} onClose={() => {}} />
      </Provider>,
    );

    fireEvent.click(screen.getByRole('menuitem', { name: '速度限制…' }));
    const popover = screen.getByText('各自的速度限制').parentElement!;
    choose(popover, '固定');

    await screen.findByDisplayValue('1024');
    for (const id of ['a', 'b']) expect(mockInvoke).toHaveBeenCalledWith('downloads_set_speed_limit', { id, speedLimit: 1024 * 1024, unlimitedWhenAway: false });
  });

  test('the status bar shows the overall limit and changes it', async () => {
    const store = createStore();
    store.set(settingsAtom, { ...store.get(settingsAtom), speedLimitMode: 'fixed', speedLimitKbps: 512 });
    render(
      <Provider store={store}>
        <Footer />
      </Provider>,
    );

    fireEvent.click(screen.getByRole('button', { name: /目前速度.*上限 512/ }));
    choose(screen.getByText('速度限制').parentElement!, '無限制');

    // The open popover hides the rest of the page from the accessibility tree.
    await waitFor(() => expect(screen.getByRole('button', { hidden: true, name: /目前速度/ })).not.toHaveTextContent('上限'));
    expect(mockInvoke).toHaveBeenCalledWith('settings_update', { settings: expect.objectContaining({ speedLimitMode: 'unlimited', speedLimitKbps: 512 }) });
  });
});
