import { describe, expect, test } from 'vitest';
import { pathProblem } from '../utils/paths';

const raw = String.raw;

describe('download folder check', () => {
  test.each([
    ['', 'empty'],
    ['   ', 'empty'],
    ['Downloads', 'notAbsolute'],
    ['C:', 'notAbsolute'],
    ['C:Downloads', 'notAbsolute'],
    [raw`C:\Down?loads`, 'invalidChars'],
    [raw`D:\a|b`, 'invalidChars'],
    [raw`D:\a:b`, 'invalidChars'],
    [raw`D:\Downloads\新資料夾`, null],
    ['D:/Downloads', null],
    [raw`\\nas\share\files`, null],
  ])('Windows %j → %s', (path, problem) => {
    expect(pathProblem(path, true)).toBe(problem);
  });

  test.each([
    ['downloads', 'notAbsolute'],
    ['/home/a/Down:loads?', null],
    ['/home/a/\u0000', 'invalidChars'],
  ])('macOS/Linux %j → %s', (path, problem) => {
    expect(pathProblem(path, false)).toBe(problem);
  });
});
