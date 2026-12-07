// Checks a folder the user typed, before anything is added: the backend creates a missing
// folder, but a relative path or a name Windows cannot store would fail (or land elsewhere).

export type PathProblem = 'empty' | 'notAbsolute' | 'invalidChars';

/** Characters Windows does not allow in a file or folder name. */
const WINDOWS_INVALID = /[<>:"|?*\u0000-\u001f]/;

export const isWindows = () => typeof navigator !== 'undefined' && /Windows/i.test(navigator.userAgent);

/** Why `path` cannot be a download folder, or null when it can. */
export function pathProblem(path: string, windows = isWindows()): PathProblem | null {
  const p = path.trim();
  if (!p) return 'empty';
  if (!windows) return p.startsWith('/') ? (p.includes('\u0000') ? 'invalidChars' : null) : 'notAbsolute';
  // C:\… or \\server\share\…
  const drive = /^[a-zA-Z]:[\\/]/.exec(p);
  const unc = /^\\\\[^\\/]+[\\/][^\\/]+/.exec(p);
  if (!drive && !unc) return 'notAbsolute';
  return WINDOWS_INVALID.test(p.slice(2)) ? 'invalidChars' : null;
}
