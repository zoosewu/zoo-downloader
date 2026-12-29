// The author's other projects (apex-code docs/API.md, "快取：先顯示上次的資料"): the last list read
// is shown at once however old it is, and read again in the background when it is a day old.
// The list is kept as the API sent it; language and "not this app" are applied when shown.
import { checkDueIn } from './appUpdate';

const PROJECTS_URL = 'https://zoosewu.github.io/apex-code/api/v1/projects.json';
const SELF = 'zoo-downloader';
const LIST_KEY = 'zoo.otherProjects';
/** Thumbnails by full URL (with its `?v=`), as data URLs: about 10 KB each, and readable offline. */
const IMAGES_KEY = 'zoo.otherProjectImages';

type Localized = string | Record<string, string>;
type ProjectLang = 'zh-TW' | 'en';

export interface Project {
  id: string;
  name: string;
  tagline?: Localized;
  platforms?: string[];
  links?: { repo?: string };
  thumbnail?: { src?: Localized } | null;
}

interface SavedList {
  at: string;
  data: { projects: Project[] };
}

export interface OtherProjects {
  projects: Project[];
  images: Record<string, string>;
}

/** The API has zh-TW and en; every other language reads en. */
export const projectLang = (language: string): ProjectLang => (language.startsWith('zh') ? 'zh-TW' : 'en');

export function pick(value: Localized | undefined, lang: ProjectLang): string {
  const text = typeof value === 'string' ? value : (value?.[lang] ?? value?.en);
  return typeof text === 'string' ? text : '';
}

const isList = (data: unknown): data is SavedList['data'] => {
  const projects = (data as SavedList['data'] | null)?.projects;
  return Array.isArray(projects) && projects.every((p) => typeof p?.id === 'string' && typeof p.name === 'string');
};

function read(key: string): unknown {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null');
  } catch {
    return null;
  }
}

function save(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage is full or blocked: read again next time.
  }
}

function savedList(): SavedList | null {
  const saved = read(LIST_KEY) as SavedList | null;
  return isList(saved?.data) ? saved : null;
}

const savedImages = () => (read(IMAGES_KEY) ?? {}) as Record<string, string>;

const others = (list: SavedList) => list.data.projects.filter((p) => p.id !== SELF && p.links?.repo);

/** What was read last, or null when nothing ever was. */
export function savedProjects(): OtherProjects | null {
  const list = savedList();
  return list && { projects: others(list), images: savedImages() };
}

/** Bring the saved list and this language's thumbnails up to date; `onChange` after each step that changed them. */
export async function refreshProjects(lang: ProjectLang, onChange: () => void = () => {}): Promise<void> {
  let list = savedList();
  if (!list || checkDueIn(list.at, Date.now()) === 0) {
    try {
      const data: unknown = await (await get(PROJECTS_URL)).json();
      if (!isList(data)) throw new Error('not a project list');
      list = { at: new Date().toISOString(), data };
      save(LIST_KEY, list);
      onChange();
    } catch (e) {
      console.warn('[about] project list:', e instanceof Error ? e.message : e);
      return; // what was saved stays
    }
  }

  const images = savedImages();
  const missing = others(list)
    .map((p) => pick(p.thumbnail?.src, lang))
    .filter((url) => url && !images[url]);
  if (!missing.length) return;
  const loaded = await Promise.all(missing.map(async (url) => [url, await loadImage(url).catch(() => '')] as const));
  // Pictures the list no longer names, in any language, are dropped.
  const named = new Set(list.data.projects.flatMap((p) => [pick(p.thumbnail?.src, 'zh-TW'), pick(p.thumbnail?.src, 'en')]));
  const kept = [...Object.entries(savedImages()), ...loaded].filter(([url, image]) => image && named.has(url));
  save(IMAGES_KEY, Object.fromEntries(kept));
  onChange();
}

async function get(url: string): Promise<Response> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res;
}

async function loadImage(url: string): Promise<string> {
  const blob = await (await get(url)).blob();
  if (!blob.type.startsWith('image/')) throw new Error(`not an image: ${blob.type}`);
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}
