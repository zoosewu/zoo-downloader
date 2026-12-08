/** About → "more by the author" follows zoo-release UI.md §2 and apex-code docs/API.md. */
import { afterEach, beforeAll, describe, expect, test, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { Provider, createStore } from 'jotai';
import AboutSettings from '../components/AboutSettings';
import i18n from '../i18n';

vi.mock('@tauri-apps/plugin-updater', () => ({ check: vi.fn() }));
vi.mock('@tauri-apps/plugin-process', () => ({ relaunch: vi.fn() }));
vi.mock('@tauri-apps/api/app', () => ({ getVersion: vi.fn(async () => '0.8.0') }));

const TAGLINE = '一句很長很長的介紹，放不下時要換行顯示完整內容，不能用刪節號截斷';

function serve(body: unknown, ok = true) {
  vi.stubGlobal('fetch', vi.fn(async () => ({ ok, status: ok ? 200 : 500, json: async () => body })));
}

function showAbout() {
  render(
    <Provider store={createStore()}>
      <AboutSettings />
    </Provider>,
  );
}

beforeAll(() => i18n.changeLanguage('zh-TW'));
afterEach(() => vi.unstubAllGlobals());

describe('more by the author', () => {
  test('cards show name, full tagline and platforms; "see all" opens the portfolio', async () => {
    serve({
      projects: [
        { id: 'zoo-downloader', name: 'Zoo Downloader', links: { repo: 'https://github.com/zoosewu/zoo-downloader' } },
        {
          id: 'zing-explore',
          name: 'Zing Explore',
          tagline: { 'zh-TW': TAGLINE, en: 'A long tagline' },
          platforms: ['windows', 'browser', 'something-new', 'macos'],
          links: { repo: 'https://github.com/zoosewu/zing-explore' },
          screenshots: [],
        },
      ],
    });
    showAbout();

    expect(await screen.findByText('Zing Explore')).toBeInTheDocument();
    expect(screen.queryByText('Zoo Downloader', { selector: 'p' })).not.toBeInTheDocument(); // not itself
    expect(screen.getByText(TAGLINE)).toBeInTheDocument(); // whole, no "…"
    // API.md names, in the list's order; values it does not know are left out.
    expect(screen.getByText('Windows · 瀏覽器 · macOS')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /查看全部/ })).toHaveAttribute('href', 'https://zoosewu.github.io/apex-code/');
  });

  test('the section is left out when the list cannot be read', async () => {
    serve({}, false);
    showAbout();
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.queryByText('作者的其他專案')).not.toBeInTheDocument();
  });
});
