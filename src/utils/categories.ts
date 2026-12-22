import type { Category } from '../backend';

/** The folder a download in `tags` is saved in: the first category, in list order, that has one. */
export function categoryFolder(categories: Category[], tags: string[]): string | null {
  return categories.find((c) => tags.includes(c.id) && c.folder.trim())?.folder.trim() ?? null;
}
