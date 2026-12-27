/** Renaming a file in the add dialog: it keeps its extension, and its link is not read again. */
import { beforeAll, beforeEach, describe, expect, test } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { mockInvoke } from './setup';
import AddDownloadsDialog from '../components/AddDownloads';
import type { AddItem } from '../backend';
import i18n from '../i18n';

const SHARE = 'https://share.example/abc';
const listed = (name: string) => ({ url: `${SHARE}#${name}`, filename: name, size: 1, folder: null, answers: {} });
const link = (url: string): AddItem => ({ url, filename: null, headers: [], pageUrl: null }) as unknown as AddItem;
let waiting: AddItem[] = [];
const calls = (command: string) => mockInvoke.mock.calls.filter(([name]) => name === command);

beforeAll(() => i18n.changeLanguage('zh-TW'));
beforeEach(() => {
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (command: string, { url }: { url?: string } = {}) => {
    if (command === 'add_window_take') return waiting.splice(0);
    if (command === 'urls_inspect') {
      return url!.startsWith(SHARE)
        ? { filename: null, module: { key: 'm@zoo', name: 'M' }, downloadable: true, autoStart: false }
        : { filename: url!.split('/').pop(), module: null, downloadable: !url!.endsWith('.php'), autoStart: false };
    }
    if (command === 'urls_list') return [listed('one.mp4'), listed('two.pdf')];
    if (command === 'categories_match' || command === 'categories_list') return [];
    return null;
  });
});

function rename(from: string, to: string) {
  const field = screen.getByDisplayValue(from);
  fireEvent.change(field, { target: { value: to } });
  fireEvent.blur(field);
}

describe('renaming in the add dialog', () => {
  test('a name without an extension takes the file’s own', async () => {
    waiting = [link('https://a.example/IMG_1.mp4')];
    render(<AddDownloadsDialog />);
    await screen.findByDisplayValue('IMG_1.mp4');
    rename('IMG_1.mp4', '假期');
    expect(await screen.findByDisplayValue('假期.mp4')).toBeInTheDocument();
    // Its categories follow the whole name.
    await waitFor(() => expect(calls('categories_match').at(-1)![1]).toMatchObject({ filename: '假期.mp4' }));
  });

  test('a page’s script is not the file’s type: the core completes the name later', async () => {
    waiting = [link('https://a.example/get.php')];
    render(<AddDownloadsDialog />);
    await screen.findByDisplayValue('get.php');
    rename('get.php', '假期');
    expect(await screen.findByDisplayValue('假期')).toBeInTheDocument();
  });

  test('a file of a shared folder is renamed without listing the share again', async () => {
    waiting = [link(SHARE)];
    render(<AddDownloadsDialog />);
    await screen.findByDisplayValue('two.pdf');
    rename('two.pdf', '報告');
    expect(await screen.findByDisplayValue('報告.pdf')).toBeInTheDocument();
    expect(screen.getByDisplayValue('one.mp4')).toBeInTheDocument();
    expect(calls('urls_list')).toHaveLength(1);
  });
});
