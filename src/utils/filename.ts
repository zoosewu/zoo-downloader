/** `.mp4`, `.tar.gz`, `.7z.001`: what says which kind of file `name` is, or `''`. A dot alone does
 * not make one: "v1.2", "S01E02.1080p" and "vol. 2" have none. Same rule as zoo-core's naming.rs. */
function extensionOf(name: string): string {
  const [, ext = ''] = /^.+?((?:\.tar)?\.(?:[a-z][a-z0-9]{0,11}|7z|3gp|3g2)(?:\.\d{3})?)$/i.exec(name) ?? [];
  return ext;
}

/** The name the user typed, with the extension of the file's own name when it has none. */
export function keepExtension(name: string, original: string | null): string {
  const ext = extensionOf(original ?? '');
  const last = ext.slice(ext.lastIndexOf('.'));
  return !ext || extensionOf(name) || name.toLowerCase().endsWith(last.toLowerCase()) ? name : name + ext;
}
