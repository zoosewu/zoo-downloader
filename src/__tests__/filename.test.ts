import { describe, expect, test } from 'vitest';
import fixture from '../../test-fixtures/keep-extension.json';
import { keepExtension } from '../utils/filename';

describe('keepExtension', () => {
  test.each(fixture.cases)('$name from $original', ({ name, original, result }) => {
    expect(keepExtension(name, original)).toBe(result);
  });

  test('an unknown original changes nothing', () => expect(keepExtension('a', null)).toBe('a'));
});
