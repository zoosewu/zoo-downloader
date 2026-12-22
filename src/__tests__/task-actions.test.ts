import { describe, expect, test } from 'vitest';
import { canRefreshLink } from '../utils/taskActions';

describe('canRefreshLink', () => {
  const task = { state: 'failed', pageUrl: 'https://site.example/page', module: null } as const;

  test('a stopped download from a known page, without a module', () => {
    expect(canRefreshLink(task)).toBe(true);
    expect(canRefreshLink({ ...task, state: 'paused' })).toBe(true);
  });

  test('not without its page, with a module, running or finished', () => {
    expect(canRefreshLink({ ...task, pageUrl: null })).toBe(false);
    expect(canRefreshLink({ ...task, module: 'baidu@zoo' })).toBe(false);
    expect(canRefreshLink({ ...task, state: 'running' })).toBe(false);
    expect(canRefreshLink({ ...task, state: 'completed' })).toBe(false);
  });
});
