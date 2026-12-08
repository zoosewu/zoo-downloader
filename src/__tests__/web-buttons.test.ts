// site/v1/zoo-downloader.js: the links it builds are the ones the app reads
// (test-fixtures/deep-links.json, also checked by src-tauri/src/deep_link.rs).
import { afterEach, beforeAll, describe, expect, test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import fixture from '../../test-fixtures/deep-links.json';

const root = join(__dirname, '..', '..');

interface ZooDownloader {
  installLink(source: string, module: string): string;
  addSourceLink(source: string): string;
  pageUrl(source: string, module?: string): string;
  catalogUrl(source: string): string;
  homepageOf(source: string, catalog: unknown): string | null;
  pagesRepo(loc: { hostname: string; pathname: string }): string | null;
  moduleOn(home: string, module?: string): string;
  page(options: { source?: string; title?: unknown; description?: unknown; into?: HTMLElement }): Promise<void>;
}

let zoo: ZooDownloader;

beforeAll(() => {
  // A classic script, as pages load it.
  window.eval(readFileSync(join(root, 'site', 'v1', 'zoo-downloader.js'), 'utf8'));
  zoo = (window as unknown as { ZooDownloader: ZooDownloader }).ZooDownloader;
});

describe('web buttons', () => {
  test.each(fixture.links)('builds $url', ({ url, link }) => {
    const built = link.kind === 'install' ? zoo.installLink(link.source, link.module!) : zoo.addSourceLink(link.source);
    expect(built).toBe(url);
  });

  test('README links go to the page that opens the app', () => {
    expect(zoo.pageUrl('a/b', 'x')).toBe('https://zoosewu.github.io/zoo-downloader/v1/open/?source=a%2Fb&module=x');
    expect(zoo.pageUrl('a/b')).toBe('https://zoosewu.github.io/zoo-downloader/v1/open/?source=a%2Fb');
  });

  test('the first address of that page still leads there', () => {
    const page = readFileSync(join(root, 'site', 'open', 'index.html'), 'utf8');
    expect(page).toContain("location.replace('../v1/open/' + location.search + location.hash)");
  });

  test('a module on its page', () => {
    expect(zoo.moduleOn('https://a.example/mods/', 'baidu')).toBe('https://a.example/mods/#module-baidu');
    expect(zoo.moduleOn('https://a.example/mods/')).toBe('https://a.example/mods/');
    expect(zoo.moduleOn('https://a.example/mods/#list', 'baidu')).toBe('https://a.example/mods/#list');
  });

  test("the way back from that page is the source's homepage, else its repository", () => {
    expect(zoo.homepageOf('a/b', { homepage: 'https://a.example/mods' })).toBe('https://a.example/mods');
    expect(zoo.homepageOf('a/b', null)).toBe('https://github.com/a/b');
    expect(zoo.homepageOf('https://github.com/a/b', {})).toBe('https://github.com/a/b');
    // Only an https page: never javascript: or plain http.
    expect(zoo.homepageOf('a/b', { homepage: 'javascript:alert(1)' })).toBe('https://github.com/a/b');
    expect(zoo.homepageOf('a/b', { homepage: 'http://a.example/' })).toBe('https://github.com/a/b');
    expect(zoo.homepageOf('https://example.com/zoo-marketplace.json', {})).toBeNull();
  });

  test('reads catalogs where the app does', () => {
    const raw = 'https://raw.githubusercontent.com/a/b/HEAD/zoo-marketplace.json';
    expect(zoo.catalogUrl('a/b')).toBe(raw);
    expect(zoo.catalogUrl('https://github.com/a/b')).toBe(raw);
    expect(zoo.catalogUrl('https://example.com/zoo-marketplace.json')).toBe('https://example.com/zoo-marketplace.json');
  });

  test('a GitHub Pages site knows its repository', () => {
    expect(zoo.pagesRepo({ hostname: 'someone.github.io', pathname: '/mods/' })).toBe('someone/mods');
    expect(zoo.pagesRepo({ hostname: 'someone.github.io', pathname: '/' })).toBe('someone/someone.github.io');
    expect(zoo.pagesRepo({ hostname: 'example.com', pathname: '/mods/' })).toBeNull();
  });

  test('defines the elements', () => {
    for (const name of ['zoo-install', 'zoo-add-source', 'zoo-catalog']) expect(customElements.get(name)).toBeDefined();
  });
});

describe('marketplace page', () => {
  afterEach(() => vi.unstubAllGlobals());

  test('fills the template with its own words and the catalog', async () => {
    const template = readFileSync(join(root, 'site', 'v1', 'page.html'), 'utf8');
    const catalog = { name: 'x', modules: [{ id: 'baidu', version: '1.3.0', description: '百度网盘' }, { id: 'mega' }] };
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => ({
        ok: true,
        text: async () => template,
        json: async () => (url === 'https://raw.githubusercontent.com/a/b/HEAD/zoo-marketplace.json' ? catalog : null),
      })),
    );
    const into = document.createElement('div');
    into.setAttribute('lang', 'zh-TW');
    document.body.append(into);
    await zoo.page({ source: 'a/b', title: 'My modules', description: { en: 'Mine', 'zh-TW': '我的' }, into });

    expect(fetch).toHaveBeenCalledWith('https://zoosewu.github.io/zoo-downloader/v1/page.html');
    expect(into.querySelector('h1')!.textContent).toBe('My modules');
    expect(into.querySelector('[data-zoo="intro"]')!.textContent).toBe('我的');
    expect(into.querySelector('[data-zoo="download"]')!.getAttribute('href')).toBe('https://github.com/zoosewu/zoo-downloader/releases/latest');
    expect(into.querySelector('[data-zoo="download"]')!.textContent).toBe('下載 Zoo Downloader');
    expect(into.querySelector('zoo-add-source')!.getAttribute('source')).toBe('a/b');
    const rows = [...into.querySelectorAll('li')];
    expect(rows.map((r) => r.id)).toEqual(['module-baidu', 'module-mega']);
    expect(rows[0].querySelector('[data-zoo="version"]')!.textContent).toBe('v1.3.0');
    expect(rows[0].querySelector('[data-zoo="description"]')!.textContent).toBe('百度网盘');
    expect(rows[1].querySelector('zoo-install')!.getAttribute('module')).toBe('mega');
    expect(into.querySelector('[data-zoo="status"]')!.textContent).toBe('');
    into.remove();
  });
});
