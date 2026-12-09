/** List logic for scan results: file kinds, noise, filtering and sorting. */
import type { DeletedFileEntry, ProbabilityTier } from '$lib/types';

export type FileKind = 'image' | 'video' | 'audio' | 'doc' | 'other';
export type SortKey = 'chance' | 'name' | 'size';

export interface ListOptions {
  query: string;
  kind: FileKind | 'all';
  showHidden: boolean;
  likelyOnly: boolean;
  /** 'found' keeps scan order. */
  sort: SortKey | 'found';
}

export const DEFAULT_OPTIONS: ListOptions = {
  query: '',
  kind: 'all',
  showHidden: false,
  likelyOnly: false,
  sort: 'chance',
};

const KINDS: Record<Exclude<FileKind, 'other'>, string[]> = {
  image: ['jpg', 'jpeg', 'png', 'gif', 'webp', 'heic', 'bmp', 'tif', 'tiff', 'raw', 'cr2', 'nef'],
  video: ['mp4', 'mov', 'mkv', 'avi', 'webm', 'm4v'],
  audio: ['mp3', 'aac', 'flac', 'wav', 'ogg', 'm4a'],
  doc: ['pdf', 'doc', 'docx', 'txt', 'md', 'rtf', 'csv', 'xls', 'xlsx', 'ppt', 'pptx'],
};

export function fileKind(name: string | null): FileKind {
  const dot = name?.lastIndexOf('.') ?? -1;
  if (!name || dot < 0) return 'other';
  const ext = name.slice(dot + 1).toLowerCase();
  const found = Object.entries(KINDS).find(([, list]) => list.includes(ext));
  return (found?.[0] as FileKind | undefined) ?? 'other';
}

export function displayName(file: DeletedFileEntry): string {
  return file.name ?? `recovered_${file.inode_id}`;
}

/** Operating-system bookkeeping and hidden files, not something a person saved. */
export function isHidden(name: string | null): boolean {
  return name !== null && /^[._]|^(thumbs\.db|desktop\.ini)$/i.test(name);
}

/** Where macOS keeps what Finder moved to the Trash: hidden, but the user's own files. */
const TRASH = '.Trashes';

export function folderLabel(name: string): string {
  return name === TRASH ? 'Trash' : name;
}

function inHiddenFolder(path: string): boolean {
  return path !== '' && path.split('/').some((part) => part !== TRASH && isHidden(part));
}

const RANK: Record<ProbabilityTier, number> = { High: 0, Medium: 1, Low: 2 };

export function listFiles(
  files: DeletedFileEntry[],
  ratings: ReadonlyMap<number, ProbabilityTier>,
  options: ListOptions
): DeletedFileEntry[] {
  const query = options.query.trim().toLowerCase();
  const shown = files.filter(
    (file) =>
      (options.showHidden || !(isHidden(file.name) || inHiddenFolder(file.path ?? ''))) &&
      (options.kind === 'all' || fileKind(file.name) === options.kind) &&
      (!options.likelyOnly || ratings.get(file.inode_id) === 'High') &&
      (!query || displayName(file).toLowerCase().includes(query))
  );
  const rank = (file: DeletedFileEntry) => {
    const tier = ratings.get(file.inode_id);
    return tier ? RANK[tier] : 3;
  };
  const compare: Record<ListOptions['sort'], (a: DeletedFileEntry, b: DeletedFileEntry) => number> =
    {
      chance: (a, b) => rank(a) - rank(b),
      name: (a, b) => displayName(a).localeCompare(displayName(b)),
      size: (a, b) => b.size_bytes - a.size_bytes,
      found: () => 0,
    };
  return shown.sort(compare[options.sort]);
}

export interface FolderRow {
  name: string;
  path: string;
  /** Matching files anywhere below this folder. */
  files: DeletedFileEntry[];
  likely: number;
}

export interface FolderView {
  folders: FolderRow[];
  files: DeletedFileEntry[];
}

/**
 * What to show for `folder`: its subfolders and its own files. While searching,
 * every match below the folder is listed instead.
 */
export function browse(
  files: DeletedFileEntry[],
  ratings: ReadonlyMap<number, ProbabilityTier>,
  options: ListOptions,
  folder: string
): FolderView {
  const prefix = folder ? `${folder}/` : '';
  const below = listFiles(files, ratings, options).filter((file) => {
    const path = file.path ?? '';
    return path === folder || path.startsWith(prefix);
  });
  if (options.query.trim()) return { folders: [], files: below };

  const folders = new Map<string, FolderRow>();
  const here: DeletedFileEntry[] = [];
  for (const file of below) {
    const path = file.path ?? '';
    if (path === folder) {
      here.push(file);
      continue;
    }
    const name = path.slice(prefix.length).split('/')[0];
    const row = folders.get(name) ?? { name, path: prefix + name, files: [], likely: 0 };
    row.files.push(file);
    if (ratings.get(file.inode_id) === 'High') row.likely += 1;
    folders.set(name, row);
  }
  return {
    folders: [...folders.values()].sort((a, b) => a.name.localeCompare(b.name)),
    files: here,
  };
}
