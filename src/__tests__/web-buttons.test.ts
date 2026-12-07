// site/v1/zoo-downloader.js: the links it builds are the ones the app reads
// (test-fixtures/deep-links.json, also checked by src-tauri/src/deep_link.rs).
import { beforeAll, describe, expect, test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import fixture from '../../test-fixtures/deep-links.json';

const root = join(__dirname, '..', '..');

interface ZooDownloader {
  installLink(source: string, module: string): string;
  addSourceLink(source: string): string;
  pageUrl(source: string, module?: string): string;
  catalogUrl(source: string): string;
  pagesRepo(loc: { hostname: string; pathname: string }): string | null;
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
    expect(zoo.pageUrl('a/b', 'x')).toBe('https://zoosewu.github.io/zoo-downloader/open/?source=a%2Fb&module=x');
    expect(zoo.pageUrl('a/b')).toBe('https://zoosewu.github.io/zoo-downloader/open/?source=a%2Fb');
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
