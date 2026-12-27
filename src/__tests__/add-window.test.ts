/** Pasted or dropped text becomes one row per http(s) link. */
import { describe, test, expect } from 'vitest';
import { linksIn } from '../utils/links';

const urls = (text: string) => linksIn(text).map((l) => l.url);
/** `[url, code]` of each link. */
const shares = (text: string) => linksIn(text).map((l) => [l.url, l.code]);

describe('links in pasted text', () => {
  test('one per line, other text and schemes ignored', () => {
    const text = [
      'https://cdn.example.com/a.mp4',
      '  http://127.0.0.1:8080/b.bin  ',
      'not a link',
      'ftp://example.com/c.zip',
      'https://例子.測試/檔案.zip',
      '',
    ].join('\r\n');
    expect(urls(text)).toEqual(['https://cdn.example.com/a.mp4', 'http://127.0.0.1:8080/b.bin', 'https://例子.測試/檔案.zip']);
  });

  test('a browser drop (uri-list) and plain text together', () => {
    expect(linksIn('https://a.example/x\nhttps://b.example/y https://c.example/z')).toHaveLength(3);
    expect(linksIn('')).toEqual([]);
  });

  test('a link inside other text, but not one that is part of something else', () => {
    expect(urls('链接：https://a.example/x。')).toEqual(['https://a.example/x']);
    expect(urls('(https://a.example/x) <https://a.example/wiki_(b)>')).toEqual(['https://a.example/x', 'https://a.example/wiki_(b)']);
    expect(urls('https://a.example/go?to=https://b.example/y')).toEqual(['https://a.example/go?to=https://b.example/y']);
    expect(urls('magnet:?xt=urn:btih:1&tr=http://tracker.example/announce')).toEqual([]);
    expect(urls('https://a.example/x https://a.example/x')).toEqual(['https://a.example/x']);
    expect(urls('https://a.example/密码.txt')).toEqual(['https://a.example/密码.txt']);
  });
});

describe('the extraction code pasted with a link', () => {
  const link = 'https://share.example/sAbC';

  test.each([
    ['链接：https://share.example/sAbC\n密码：u36vt8', 'u36vt8'],
    ['链接：https://share.example/sAbC 密码：u36vt8', 'u36vt8'],
    ['链接:https://share.example/sAbC密码:u36vt8', 'u36vt8'],
    ['链接：https://share.example/sAbC，提取码：u36vt8。', 'u36vt8'],
    ['連結 https://share.example/sAbC（提取碼: u36vt8）', 'u36vt8'],
    ['通过网盘分享的文件：a.zip\n链接: https://share.example/sAbC 提取码: u36v \n--来自百度网盘超级会员v5的分享', 'u36v'],
    ['https://share.example/sAbC 访问密码 a#1!', 'a#1!'],
    ['https://share.example/sAbC\nPassword: u36vt8', 'u36vt8'],
    ['提取码：u36vt8 链接：https://share.example/sAbC', 'u36vt8'],
    ['https://share.example/sAbC 文件解压密码：zip1 提取码：u36vt8', 'u36vt8'],
    ['https://share.example/sAbC 解压密码：zip1', undefined],
    ['https://share.example/sAbC 密码：无', undefined],
    ['https://share.example/sAbC', undefined],
  ])('%s', (text, code) => {
    expect(shares(text)).toEqual([[link, code]]);
  });

  test('each link has its own', () => {
    const text = '链接：https://a.example/1 提取码：aaaa\n链接：https://a.example/2\n链接：https://a.example/3 提取码：cccc';
    expect(shares(text)).toEqual([
      ['https://a.example/1', 'aaaa'],
      ['https://a.example/2', undefined],
      ['https://a.example/3', 'cccc'],
    ]);
  });
});
