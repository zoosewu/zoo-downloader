/** About → "more by the author" follows zoo-release UI.md §2 and apex-code docs/API.md. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { act, cleanup, render, renderHook, screen, waitFor } from '@testing-library/react';
import { Provider, createStore } from 'jotai';
import type { ReactNode } from 'react';
import AboutSettings from '../components/AboutSettings';
import { useAutomaticUpdateChecks } from '../hooks/useAppUpdate';
import { settingsAtom } from '../stores/settingsStore';
import i18n from '../i18n';

vi.mock('@tauri-apps/plugin-updater', () => ({ check: vi.fn(async () => null) }));
vi.mock('@tauri-apps/plugin-process', () => ({ relaunch: vi.fn() }));
vi.mock('../hooks/useUpdateSettings', () => ({ useUpdateSettings: () => updateSettings }));
vi.mock('@tauri-apps/api/app', () => ({ getVersion: vi.fn(async () => '0.8.0') }));

const updateSettings = vi.hoisted(() => vi.fn(async () => {}));

const LIST = 'https://zoosewu.github.io/apex-code/api/v1/projects.json';
const THUMB = 'https://zoosewu.github.io/apex-code/thumbnails/zing-explore';
const DAY = 24 * 60 * 60 * 1000;
const TAGLINE = '一句很長很長的介紹，放不下時要換行顯示完整內容，不能用刪節號截斷';

const zing = (name = 'Zing Explore', v = '1') => ({
  id: 'zing-explore',
  name,
  tagline: { 'zh-TW': TAGLINE, en: 'A long tagline' },
  platforms: ['windows', 'browser', 'something-new', 'macos'],
  links: { repo: 'https://github.com/zoosewu/zing-explore' },
  thumbnail: { src: { 'zh-TW': `${THUMB}.zh-TW.jpg?v=${v}`, en: `${THUMB}.en.jpg?v=${v}` }, width: 320, height: 200 },
  screenshots: [{ src: { 'zh-TW': 'https://example.test/full.png', en: 'https://example.test/full.png' } }],
});
const self = { id: 'zoo-downloader', name: 'Zoo Downloader', links: { repo: 'https://github.com/zoosewu/zoo-downloader' } };

/** The network: this list and a picture per URL; `null` is offline. */
function serve(list: unknown) {
  const fetch = vi.fn(async (url: string) => {
    if (list === null) throw new TypeError('Failed to fetch');
    if (url === LIST) return { ok: true, status: 200, json: async () => list };
    return { ok: true, status: 200, blob: async () => new Blob([url], { type: 'image/jpeg' }) };
  });
  vi.stubGlobal('fetch', fetch);
  return () => fetch.mock.calls.map(([url]) => url);
}

function showAbout() {
  return render(
    <Provider store={createStore()}>
      <AboutSettings />
    </Provider>,
  );
}

const picture = () => document.querySelector('img');
const settle = () => act(() => new Promise((r) => setTimeout(r, 20)));

/** Open the page once online, then close it and let the saved list grow `age` old. */
async function opened(age: number, project = zing()) {
  serve({ projects: [self, project] });
  showAbout();
  await waitFor(() => expect(picture()).toBeInTheDocument());
  cleanup();
  const saved = JSON.parse(localStorage.getItem('zoo.otherProjects')!);
  localStorage.setItem('zoo.otherProjects', JSON.stringify({ ...saved, at: new Date(Date.now() - age).toISOString() }));
}

beforeEach(async () => {
  localStorage.clear();
  await i18n.changeLanguage('zh-TW');
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe('more by the author', () => {
  test('cards show name, full tagline and platforms; "see all" opens the portfolio', async () => {
    serve({ projects: [self, zing()] });
    showAbout();

    expect(await screen.findByText('Zing Explore')).toBeInTheDocument();
    expect(screen.queryByText('Zoo Downloader', { selector: 'p' })).not.toBeInTheDocument(); // not itself
    expect(screen.getByText(TAGLINE)).toBeInTheDocument(); // whole, no "…"
    // API.md names, in the list's order; values it does not know are left out.
    expect(screen.getByText('Windows · 瀏覽器 · macOS')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /查看全部/ })).toHaveAttribute('href', 'https://zoosewu.github.io/apex-code/');
  });

  test('the picture is the thumbnail, never the full screenshot', async () => {
    const requested = serve({ projects: [zing()] });
    showAbout();
    await waitFor(() => expect(picture()?.getAttribute('src')).toMatch(/^data:image\/jpeg/));
    expect(requested()).toEqual([LIST, `${THUMB}.zh-TW.jpg?v=1`]);
  });

  test('a project without a thumbnail keeps its card', async () => {
    serve({ projects: [{ ...zing(), thumbnail: null }] });
    showAbout();
    expect(await screen.findByText('Zing Explore')).toBeInTheDocument();
    expect(picture()).toBeNull();
  });

  test('never read and offline: the section is left out', async () => {
    serve(null);
    showAbout();
    await settle();
    expect(screen.queryByText('作者的其他專案')).not.toBeInTheDocument();
  });

  test('an old list is shown at once, pictures too, and stays when offline', async () => {
    await opened(30 * DAY);
    const requested = serve(null);
    showAbout();
    expect(screen.getByText('Zing Explore')).toBeInTheDocument();
    expect(picture()).toBeInTheDocument();
    await settle();
    expect(requested()).toEqual([LIST]);
    expect(screen.getByText('Zing Explore')).toBeInTheDocument();
    expect(picture()).toBeInTheDocument();
  });

  test('a list read within the day is not read again', async () => {
    await opened(DAY / 2);
    const requested = serve({ projects: [zing('New Name')] });
    showAbout();
    await settle();
    expect(requested()).toEqual([]);
    expect(screen.getByText('Zing Explore')).toBeInTheDocument();
  });

  test('an old list is replaced in the background; a changed picture is read by its new URL', async () => {
    await opened(2 * DAY);
    const requested = serve({ projects: [zing('New Name', '2')] });
    showAbout();
    expect(screen.getByText('Zing Explore')).toBeInTheDocument();
    expect(await screen.findByText('New Name')).toBeInTheDocument();
    await waitFor(() => expect(picture()).toBeInTheDocument());
    expect(requested()).toEqual([LIST, `${THUMB}.zh-TW.jpg?v=2`]);
    expect(Object.keys(JSON.parse(localStorage.getItem('zoo.otherProjectImages')!))).toEqual([`${THUMB}.zh-TW.jpg?v=2`]);
  });

  test('an answer in another format does not replace what was saved', async () => {
    await opened(2 * DAY);
    serve({ projects: 'moved' });
    showAbout();
    await settle();
    expect(screen.getByText('Zing Explore')).toBeInTheDocument();
    expect(localStorage.getItem('zoo.otherProjects')).toContain('Zing Explore');
  });

  test('another language needs only its own pictures', async () => {
    await opened(0);
    const requested = serve({ projects: [] });
    await i18n.changeLanguage('en');
    showAbout();
    expect(screen.getByText('A long tagline')).toBeInTheDocument();
    await waitFor(() => expect(picture()).toBeInTheDocument());
    expect(requested()).toEqual([`${THUMB}.en.jpg?v=1`]);
  });
});

describe('read along with the automatic update check', () => {
  async function aMinuteAfterStart(checkAppUpdates: boolean, updateLastCheck: string | null = null) {
    vi.stubEnv('DEV', false);
    vi.useFakeTimers();
    const requested = serve({ projects: [zing()] });
    const store = createStore();
    store.set(settingsAtom, { ...store.get(settingsAtom), checkAppUpdates, updateLastCheck });
    const wrapper = ({ children }: { children: ReactNode }) => <Provider store={store}>{children}</Provider>;
    renderHook(() => useAutomaticUpdateChecks(true), { wrapper });
    await act(() => vi.advanceTimersByTimeAsync(61_000));
    return requested();
  }

  test('list and pictures are saved before the page is opened', async () => {
    expect(await aMinuteAfterStart(true)).toEqual([LIST, `${THUMB}.zh-TW.jpg?v=1`]);
  });

  test('also when the update check itself is not due', async () => {
    expect(await aMinuteAfterStart(true, new Date().toISOString())).toContain(LIST);
  });

  test('not when automatic checks are off', async () => {
    expect(await aMinuteAfterStart(false)).toEqual([]);
  });
});
