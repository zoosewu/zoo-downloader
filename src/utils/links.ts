import type { AddItem } from '../backend';

/** What introduces a share's code (提取码, 访问密码, Password), with the words before it. */
const LABEL = '([^\\x00-\\x7f：，。；、]{0,12}?)(?:(?:提取|[访訪][问問]|存取|分享)[码碼]|密[码碼]|パスワード)';
const CODE = new RegExp(`(?:${LABEL}|\\b(?:extraction code|password|passcode|pwd))(?:\\s*[:：=]\\s*|\\s*[是为為]\\s*|\\s+)([!-~]+)`, 'gi');
/** A code right after the link, without a space: `https://…，提取码：abcd`. */
const GLUED_CODE = new RegExp(`[,;([，。；、（【]*${LABEL}\\s*[:：]`);
/** The password of the archive inside (解压密码) does not open the share. */
const ARCHIVE = /解[压壓]|[压壓][缩縮]/;

const LINK = /https?:\/\/[^\s"<>]+/gi;

function isLink(url: string): boolean {
  try {
    return !!new URL(url).hostname;
  } catch {
    return false;
  }
}

/** The code in the text around a link, if any. */
function codeIn(text: string): string | undefined {
  for (const [, words, code] of text.matchAll(CODE)) {
    const value = code.replace(/[,;)\]]+$/, '');
    if (value && !ARCHIVE.test(words ?? '')) return value;
  }
}

/** http(s) links in pasted or dropped text, each once, with the extraction code written next to
 * it: `链接：https://… 提取码：abcd`, the way file-sharing sites copy a share. */
export function linksIn(text: string): AddItem[] {
  const found: { url: string; start: number; end: number }[] = [];
  for (const match of text.matchAll(LINK)) {
    const start = match.index;
    // Part of something else: a magnet link's tracker, another scheme's path.
    if (/[\w=/&?%#.+-]/.test(text[start - 1] ?? '')) continue;
    let url = match[0];
    const glued = url.search(GLUED_CODE);
    if (glued > 0) url = url.slice(0, glued);
    url = url.replace(/[，。；、）】」』》]+$/, '');
    if (!url.includes('(')) url = url.replace(/\)+$/, '');
    if (isLink(url)) found.push({ url, start, end: start + url.length });
  }

  const items = new Map<string, AddItem>();
  found.forEach(({ url, end }, i) => {
    // A code belongs to the link before it.
    const code = codeIn(text.slice(end, found[i + 1]?.start));
    const known = items.get(url);
    if (!known) items.set(url, { url, filename: null, headers: [], pageUrl: null, ...(code && { code }) });
    else if (code) known.code ??= code;
  });
  // `提取码：abcd 链接：https://…`: with one link there is no doubt whose it is.
  if (items.size === 1) {
    const [only] = items.values();
    const code = only.code ?? codeIn(text.slice(0, found[0].start));
    if (code) only.code = code;
  }
  return [...items.values()];
}

/** Links in something dropped on the page: links dragged from a browser, or text files. */
export async function linksDropped(data: DataTransfer): Promise<AddItem[]> {
  const texts = await Promise.all([...data.files].filter((f) => /\.txt$/i.test(f.name)).map((f) => f.text()));
  texts.push(data.getData('text/uri-list'), data.getData('text/plain'));
  return linksIn(texts.join('\n'));
}
