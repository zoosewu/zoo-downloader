/** Pasting the text a file-sharing site copies: its link goes to the list with its code. */
import { beforeAll, beforeEach, expect, test } from 'vitest';
import { createEvent, fireEvent, render, screen } from '@testing-library/react';
import { mockInvoke } from './setup';
import AddDownloadsDialog from '../components/AddDownloads';
import type { AddItem } from '../backend';
import i18n from '../i18n';

const SHARE = 'https://share.example/abc';
let waiting: AddItem[] = [];
const calls = (command: string) => mockInvoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

beforeAll(() => i18n.changeLanguage('zh-TW'));
beforeEach(() => {
  waiting = [{ url: 'https://a.example/x.zip', filename: null, headers: [], pageUrl: null }];
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (command: string, { url, code }: { url?: string; code?: string | null } = {}) => {
    // The dialog opens for a link that waits.
    if (command === 'add_window_take') return waiting.splice(0);
    if (command === 'categories_match' || command === 'categories_list') return [];
    if (command === 'urls_inspect') return url !== SHARE ? { filename: 'x.zip', module: null, downloadable: true, autoStart: false } : { filename: null, module: { key: 'm@zoo', name: 'M' }, downloadable: true, autoStart: false };
    if (command === 'urls_list') return [{ url: SHARE, filename: 'one.mp4', size: 1, folder: null, answers: code ? { pwd: code } : {} }];
    return null;
  });
});

/** Whether the field was left to take the text itself. */
function paste(text: string) {
  const field = screen.getByRole('textbox', { name: i18n.t('addWindow.pastePlaceholder') });
  const event = createEvent.paste(field, { clipboardData: { getData: () => text } });
  fireEvent(field, event);
  return !event.defaultPrevented;
}

test('a share text is added at once and its code is given to the module', async () => {
  render(<AddDownloadsDialog />);
  await screen.findByDisplayValue('x.zip');
  expect(paste(`链接：${SHARE}\n密码：u36vt8`)).toBe(false);
  expect(await screen.findByDisplayValue('one.mp4')).toBeInTheDocument();
  expect(calls('urls_list')).toEqual([{ url: SHARE, code: 'u36vt8' }]);
});

test('a link alone stays in the field', async () => {
  render(<AddDownloadsDialog />);
  await screen.findByDisplayValue('x.zip');
  expect(paste(` ${SHARE}\n`)).toBe(true);
  expect(calls('urls_list')).toEqual([]);
});
