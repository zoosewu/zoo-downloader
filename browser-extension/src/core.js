// Everything the extension does, with the `chrome` API passed in so tests can fake it.
// background.js only wires these to browser events. Protocol: docs/architecture/browser-extension.md.

export const HOST = 'com.zoo.downloader';
export const PROTOCOL = 1;
export const MENU_ID = 'zoo-download';
/** "Save with Zoo Downloader…": always the app's add window, to choose where. */
export const MENU_ASK_ID = 'zoo-download-ask';
export const TAKEOVER_TIMEOUT_MS = 15_000;
// A URL the app refused is left to the browser for this long, so retrying it in the browser works.
export const FALLBACK_MS = 60_000;
// The modules' URL patterns from the app are asked for again after this long.
export const PATTERNS_MAX_AGE_MS = 5 * 60_000;
// A page sent to the app is not sent again for this long: reloads, back and forward.
export const PAGE_REPEAT_MS = 10 * 60_000;

/** Send one request to the app through zoo-native-host. Always resolves to `{ ok, ... }`. */
export function send(chrome, request) {
  return new Promise((resolve) => {
    chrome.runtime.sendNativeMessage(HOST, { v: PROTOCOL, ...request }, (answer) => {
      const error = chrome.runtime.lastError;
      if (error) {
        // "Specified native messaging host not found." / "...is forbidden.": the app never registered it.
        const notInstalled = /not found|forbidden/i.test(error.message ?? '');
        resolve({ ok: false, code: notInstalled ? 'notInstalled' : 'internal', message: error.message ?? '' });
      } else {
        resolve(answer ?? { ok: false, code: 'internal', message: 'no answer' });
      }
    });
  });
}

function withTimeout(promise, ms) {
  const timeout = new Promise((resolve) => setTimeout(() => resolve({ ok: false, code: 'timeout', message: '' }), ms));
  return Promise.race([promise, timeout]);
}

/**
 * The cookie store a request comes from: an InPrivate window has its own. A context-menu click
 * has a tab, which names its store; a download has only `incognito`. `undefined` is the regular
 * store; `null` means an InPrivate request whose store is not found, which then sends no
 * cookies rather than the regular window's (that would carry its sign-ins into InPrivate).
 */
async function cookieStore(chrome, { tabId, incognito }) {
  if (!incognito) return undefined;
  const stores = await chrome.cookies.getAllCookieStores().catch(() => []);
  const own = stores.find((s) => tabId !== undefined && s.tabIds.includes(tabId)) ?? stores.find((s) => s.id !== '0');
  return own?.id ?? null;
}

/**
 * The `add` request for `url`, with the cookies the browser keeps for it, from the window's
 * own store (InPrivate has a separate one). The extension runs in InPrivate windows only when
 * the user allows it there; then it works the same as in other windows.
 */
export async function addRequest(chrome, { url, filename, size, referer, userAgent, tabId, incognito, ask }) {
  const request = { type: 'add', url };
  if (ask) request.ask = true;
  if (filename) request.filename = filename;
  // Lets the app recognise a file it waits a fresh link for, even when the site renamed it.
  if (size > 0) request.size = size;
  if (referer) request.referer = referer;
  if (userAgent) request.userAgent = userAgent;
  const store = await cookieStore(chrome, { tabId, incognito });
  if (store !== null) {
    const cookies = await chrome.cookies.getAll(store === undefined ? { url } : { url, storeId: store }).catch(() => []);
    if (cookies.length) request.cookie = cookies.map((c) => `${c.name}=${c.value}`).join('; ');
  }
  return request;
}

/**
 * Ask whether the app runs (this never starts it). Its answer carries the URL patterns of the
 * enabled modules, kept for matching pages; when the app is not running the last ones stay.
 */
export async function ping(chrome, now = Date.now()) {
  const answer = await send(chrome, { type: 'ping' });
  await chrome.storage.local.set(answer.ok ? { patterns: answer.patterns ?? [], patternsAt: now } : { patternsAt: now });
  return answer;
}

/** The popup's connection line for a ping answer. */
export function statusKey(answer) {
  if (answer.ok) return 'statusConnected';
  const keys = { notInstalled: 'statusNotInstalled', appNotRunning: 'statusNotRunning', unsupportedVersion: 'statusVersion' };
  return keys[answer.code] ?? 'statusError';
}

export function errorText(chrome, answer) {
  return chrome.i18n.getMessage(`error_${answer.code}`, [answer.message ?? '']) || answer.message || answer.code;
}

// ---- context menu ----

export function createMenu(chrome) {
  chrome.contextMenus.removeAll(() => {
    const contexts = ['link', 'image', 'video', 'audio'];
    chrome.contextMenus.create({ id: MENU_ID, title: chrome.i18n.getMessage('menuDownload'), contexts });
    chrome.contextMenus.create({ id: MENU_ASK_ID, title: chrome.i18n.getMessage('menuSaveAs'), contexts });
  });
}

export async function onMenuClick(chrome, info, tab, userAgent) {
  const url = info.linkUrl || info.srcUrl;
  if ((info.menuItemId !== MENU_ID && info.menuItemId !== MENU_ASK_ID) || !url) return;
  const request = await addRequest(chrome, {
    ask: info.menuItemId === MENU_ASK_ID,
    url,
    referer: info.frameUrl || info.pageUrl,
    userAgent,
    tabId: tab?.id,
    incognito: Boolean(tab?.incognito),
  });
  const answer = await send(chrome, request);
  if (answer.ok) flashBadge(chrome);
  else notify(chrome, errorText(chrome, answer));
}

function flashBadge(chrome) {
  chrome.action.setBadgeBackgroundColor({ color: '#189172' }); // the app's brand color, hsl(165 72% 33%)
  chrome.action.setBadgeText({ text: '✓' });
  setTimeout(() => chrome.action.setBadgeText({ text: '' }), 2000);
}

function notify(chrome, message) {
  chrome.notifications.create({
    type: 'basic',
    iconUrl: 'icons/icon128.png',
    title: chrome.i18n.getMessage('extName'),
    message,
  });
}

// ---- download takeover ----

export async function takeoverEnabled(chrome) {
  const { takeover = true } = await chrome.storage.local.get('takeover');
  return takeover;
}

const basename = (path) => path.split(/[\\/]/).pop() ?? '';

/** Whether a new browser download should go to the app instead (InPrivate ones too, when the
 * user allowed the extension there). */
export function shouldTakeOver(item, { enabled, fallbacks, now }) {
  const url = item.finalUrl || item.url;
  if (!enabled || item.byExtensionId) return false;
  // blob:, data:, file: and browser-internal URLs only exist inside the browser.
  if (!/^https?:/i.test(url)) return false;
  return !(fallbacks.get(url) > now);
}

/**
 * The `downloads.onDeterminingFilename` listener. The browser has the final file name by then
 * (Content-Disposition included). Downloads the app accepts are cancelled and erased from the
 * browser's list; anything else continues in the browser.
 */
export function createTakeover(chrome, { userAgent, now = Date.now, timeoutMs = TAKEOVER_TIMEOUT_MS } = {}) {
  const fallbacks = new Map();
  return (item, suggest) => {
    let suggested = false;
    const keep = () => {
      if (suggested) return;
      suggested = true;
      try {
        suggest();
      } catch {
        // The download is gone (cancelled); nothing to suggest for.
      }
    };
    (async () => {
      const enabled = await takeoverEnabled(chrome);
      if (!shouldTakeOver(item, { enabled, fallbacks, now: now() })) return keep();
      const url = item.finalUrl || item.url;
      const request = await addRequest(chrome, {
        url,
        filename: basename(item.filename),
        size: item.fileSize > 0 ? item.fileSize : item.totalBytes,
        referer: item.referrer,
        userAgent,
        incognito: Boolean(item.incognito),
      });
      const answer = await withTimeout(send(chrome, request), timeoutMs);
      if (!answer.ok) {
        fallbacks.set(url, now() + FALLBACK_MS);
        return keep();
      }
      await chrome.downloads.cancel(item.id);
      await chrome.downloads.erase({ id: item.id });
      flashBadge(chrome);
      keep();
    })().catch(keep);
    return true;
  };
}

// ---- pages a module handles ----

export async function pageTakeoverEnabled(chrome) {
  const { pageTakeover = false } = await chrome.storage.local.get('pageTakeover');
  return pageTakeover;
}

/** `*` matches any run of characters; everything else literally. */
function glob(pattern, text) {
  const [p, t] = [[...pattern], [...text]];
  let [pi, ti, star, matched] = [0, 0, -1, 0];
  while (ti < t.length) {
    if (p[pi] === '*') [star, matched, pi] = [pi, ti, pi + 1];
    else if (pi < p.length && p[pi] === t[ti]) [pi, ti] = [pi + 1, ti + 1];
    else if (star >= 0) [pi, matched, ti] = [star + 1, matched + 1, matched + 1];
    else return false;
  }
  return p.slice(pi).every((c) => c === '*');
}

/**
 * Whether `url` matches a module's `urlPatterns` entry, as the app decides it
 * (zoo-module-client `url_matches`; test-fixtures/url-patterns.json holds both to the same
 * cases): scheme, host and the rest compared apart, so `*` never crosses from the host into
 * the path; scheme and host ignore case; the fragment is ignored.
 */
export function urlMatches(pattern, url) {
  const split = (s) => {
    const at = s.indexOf('://');
    if (at < 0) return null;
    const rest = s.slice(at + 3);
    const slash = rest.indexOf('/');
    const [host, path] = slash < 0 ? [rest, '/'] : [rest.slice(0, slash), rest.slice(slash)];
    return [s.slice(0, at).toLowerCase(), host.toLowerCase(), path];
  };
  const [p, u] = [split(pattern), split(url.split('#')[0])];
  return Boolean(p && u) && p[0] === u[0] && glob(p[1], u[1]) && glob(p[2], u[2]);
}

/** The modules' patterns, asking the app again when they are old. */
async function patterns(chrome, now) {
  const { patterns = [], patternsAt = 0 } = await chrome.storage.local.get(['patterns', 'patternsAt']);
  if (now - patternsAt < PATTERNS_MAX_AGE_MS) return patterns;
  const answer = await ping(chrome, now);
  return answer.ok ? (answer.patterns ?? []) : patterns;
}

/**
 * The `tabs.onUpdated` listener: a page the user opens whose URL a module handles goes to the
 * app, which downloads it or opens its add window as its settings say; the tab stays. Only URLs
 * matching a module's patterns ever leave the browser. Off unless turned on in the popup.
 */
export function createPageTakeover(chrome, { userAgent, now = Date.now } = {}) {
  // Pages being looked at right now: the browser often reports one URL twice in a row.
  const checking = new Set();
  return (tabId, change, tab) => {
    const url = change.url;
    const page = url?.split('#')[0];
    if (!page || !/^https?:/i.test(page) || checking.has(page)) return;
    checking.add(page);
    (async () => {
      if (!(await pageTakeoverEnabled(chrome))) return;
      const time = now();
      if (!(await patterns(chrome, time)).some((p) => urlMatches(p, page))) return;
      // Kept in session storage: the worker may be stopped between a page and its reload.
      const { pagesSent = {} } = await chrome.storage.session.get('pagesSent');
      if (pagesSent[page] > time - PAGE_REPEAT_MS) return;
      const recent = Object.fromEntries(Object.entries(pagesSent).filter(([, at]) => at > time - PAGE_REPEAT_MS));
      await chrome.storage.session.set({ pagesSent: { ...recent, [page]: time } });
      const request = await addRequest(chrome, { url, userAgent, tabId, incognito: Boolean(tab?.incognito) });
      const answer = await send(chrome, { ...request, page: true });
      if (answer.ok) flashBadge(chrome);
      // A pattern matched but the module's urlRegex did not: an ordinary page.
      else if (answer.code !== 'unhandled') notify(chrome, errorText(chrome, answer));
    })()
      .catch(() => {})
      .finally(() => checking.delete(page));
  };
}
