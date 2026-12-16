import { pageTakeoverEnabled, ping, statusKey, takeoverEnabled } from './src/core.js';

const $ = (id) => document.getElementById(id);
const t = (key) => chrome.i18n.getMessage(key);

$('status').textContent = t('statusChecking');

/** A switch kept in `chrome.storage.local` under `key`; `hint` shows on hover. */
async function toggle(id, key, enabled, hint) {
  $(`${id}-label`).textContent = t(key);
  $(`${id}-row`).title = t(hint);
  const box = $(id);
  box.checked = await enabled(chrome);
  box.addEventListener('change', () => chrome.storage.local.set({ [key]: box.checked }));
}
// The one limit worth knowing before turning it on: downloads made by a form POST.
await toggle('takeover', 'takeover', takeoverEnabled, 'takeoverLimit');
await toggle('page-takeover', 'pageTakeover', pageTakeoverEnabled, 'pageTakeoverHint');

// Also refreshes the modules' URL patterns.
const answer = await ping(chrome);
$('dot').className = `dot ${answer.ok ? 'ok' : 'bad'}`;
$('status').textContent = t(statusKey(answer));
