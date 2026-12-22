// Site settings as the settings page shows and edits them.
import type { SiteProxy } from '../backend';

export const KB = 1024;
export const MB = 1024 * KB;

/** One `Name: value` per line. */
export const showHeaders = (headers: Array<[string, string]>) => headers.map(([name, value]) => `${name}: ${value}`).join('\n');

/** `Name: value` lines (blank ones skipped); `null` when a line has no name. */
export function parseHeaders(text: string): Array<[string, string]> | null {
  const headers: Array<[string, string]> = [];
  for (const line of text.split('\n').map((l) => l.trim()).filter(Boolean)) {
    const at = line.indexOf(':');
    if (at <= 0) return null;
    headers.push([line.slice(0, at).trim(), line.slice(at + 1).trim()]);
  }
  return headers;
}

/** The proxy choice as one select value: `default`, `direct`, `pool` or `only:<proxy id>`. */
export const proxyValue = (proxy: SiteProxy) => (proxy.mode === 'only' ? `only:${proxy.id}` : proxy.mode);

export function toProxy(value: string): SiteProxy {
  if (value.startsWith('only:')) return { mode: 'only', id: value.slice('only:'.length) };
  return { mode: value as 'default' | 'direct' | 'pool' };
}
