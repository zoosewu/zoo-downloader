import { describe, expect, test } from 'vitest';
import { parseHeaders, proxyValue, showHeaders, toProxy } from '../utils/siteSettings';

describe('site setting headers', () => {
  test('one "Name: value" per line, blank lines skipped, colons in values kept', () => {
    expect(parseHeaders('Referer: https://a.example/x\n\n  X-Token:  a:b  ')).toEqual([
      ['Referer', 'https://a.example/x'],
      ['X-Token', 'a:b'],
    ]);
    expect(parseHeaders('')).toEqual([]);
  });

  test('a line without a name is refused', () => {
    expect(parseHeaders('no colon')).toBeNull();
    expect(parseHeaders(': value')).toBeNull();
  });

  test('shown as typed', () => {
    const headers: Array<[string, string]> = [['A', '1'], ['B', 'x: y']];
    expect(parseHeaders(showHeaders(headers))).toEqual(headers);
  });
});

describe('site setting proxy', () => {
  test('round-trips through the select value', () => {
    for (const proxy of [{ mode: 'default' }, { mode: 'direct' }, { mode: 'pool' }, { mode: 'only', id: 'p-1' }] as const) {
      expect(toProxy(proxyValue(proxy))).toEqual(proxy);
    }
  });
});
