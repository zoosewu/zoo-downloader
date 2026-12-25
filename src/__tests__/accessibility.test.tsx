/** Names for screen readers, what is read out on its own, and readable colors. */
import { beforeAll, describe, expect, test, vi } from 'vitest';
import { act, render, screen } from '@testing-library/react';
import { getContrastRatio } from '@mui/material/styles';
import { Provider } from 'jotai';
import Announcer from '../components/Announcer';
import GeneralSettings from '../components/GeneralSettings';
import DownloadSettings from '../components/DownloadSettings';
import { backend, type DownloadEvent, type Task } from '../backend';
import { darkTheme, lightTheme } from '../styles/theme';
import i18n from '../i18n';

beforeAll(() => i18n.changeLanguage('zh-TW'));

test('a setting is named by its row', () => {
  render(
    <Provider>
      <GeneralSettings />
      <DownloadSettings />
    </Provider>,
  );
  for (const name of [/^語言/, /^主題/, /^介面大小/]) expect(screen.getByRole('combobox', { name })).toBeVisible();
  // Every control has a name.
  for (const role of ['combobox', 'spinbutton', 'switch', 'checkbox', 'button', 'textbox'])
    for (const control of screen.queryAllByRole(role)) expect(control).toHaveAccessibleName();
});

test('added, completed and failed downloads are read out, together; old ones and progress are not', async () => {
  vi.useFakeTimers();
  const task = (id: string, state = 'running') => ({ id, name: `${id}.zip`, finalPath: null, state }) as Task;
  let send: (event: DownloadEvent) => void = () => {};
  vi.spyOn(backend.events, 'onDownloadEvent').mockImplementation(async (handler) => {
    send = handler;
    return () => {};
  });
  vi.spyOn(backend.downloads, 'list').mockResolvedValue([task('old')]);
  render(<Announcer ready />);
  await act(() => vi.advanceTimersByTimeAsync(0));
  const said = async (...events: DownloadEvent[]) => {
    events.forEach(send);
    await act(() => vi.advanceTimersByTimeAsync(600));
    return screen.getByRole('status').textContent;
  };
  expect(await said({ type: 'upserted', data: task('old') })).toBe('');
  expect(await said({ type: 'upserted', data: task('a') }, { type: 'upserted', data: task('b') }, { type: 'upserted', data: task('a') })).toBe(
    '已加入 2 個下載。',
  );
  expect(await said({ type: 'finished', data: task('a', 'completed') })).toBe('a.zip 下載完成。');
  expect(await said({ type: 'finished', data: task('b', 'failed') }, { type: 'finished', data: task('old', 'failed') })).toBe('2 個下載失敗。');
  vi.useRealTimers();
});

describe.each([
  ['light', lightTheme],
  ['dark', darkTheme],
])('%s theme contrast (WCAG AA)', (_, { palette }) => {
  const surfaces = [palette.background.paper, palette.background.default];
  test('text', () => {
    for (const surface of surfaces)
      for (const color of [palette.text.primary, palette.text.secondary, palette.primary.main, palette.error.main])
        expect(getContrastRatio(color, surface), `${color} on ${surface}`).toBeGreaterThanOrEqual(4.5);
  });
  test('buttons and status labels', () => {
    for (const { main, contrastText } of [palette.primary, palette.info, palette.warning, palette.error, palette.success]) {
      expect(getContrastRatio(contrastText, main), `${contrastText} on ${main}`).toBeGreaterThanOrEqual(4.5);
      for (const surface of surfaces) expect(getContrastRatio(main, surface), `${main} on ${surface}`).toBeGreaterThanOrEqual(3);
    }
  });
});
