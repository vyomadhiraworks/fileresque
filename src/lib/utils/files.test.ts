import type { DeletedFileEntry, ProbabilityTier } from '$lib/types';
import { describe, expect, it } from 'vitest';
import {
  DEFAULT_OPTIONS,
  type ListOptions,
  browse,
  fileKind,
  folderLabel,
  isHidden,
  listFiles,
} from './files';

const entry = (inode_id: number, name: string | null, size_bytes = 1): DeletedFileEntry => ({
  inode_id,
  name,
  size_bytes,
  deleted_at: null,
  extents: [],
  filesystem: 'ExFAT',
});

const files = [
  entry(1, 'b.jpg', 10),
  entry(2, 'a.mp4', 30),
  entry(3, '._b.jpg'),
  entry(4, 'c.pdf', 20),
  entry(5, null),
];
const ratings = new Map<number, ProbabilityTier>([
  [1, 'Low'],
  [2, 'Medium'],
  [4, 'High'],
]);

describe('file list logic', () => {
  it('classifies kinds and noise', () => {
    expect(['x.HEIC', 'x.mov', 'x.mp3', 'x.docx', 'x', null].map(fileKind)).toEqual([
      'image',
      'video',
      'audio',
      'doc',
      'other',
      'other',
    ]);
    expect(['._a', '.DS_Store', '_x', 'Thumbs.db', 'a_b.txt', null].map(isHidden)).toEqual([
      true,
      true,
      true,
      true,
      false,
      false,
    ]);
  });

  it.each<[string, Partial<ListOptions>, number[]]>([
    ['default: no noise, best chance first', {}, [4, 2, 1, 5]],
    ['hidden shown', { showHidden: true }, [4, 2, 1, 3, 5]],
    ['images only', { kind: 'image' }, [1]],
    ['likely only', { likelyOnly: true }, [4]],
    ['search', { query: ' A.MP ' }, [2]],
    ['by name', { sort: 'name' }, [2, 1, 4, 5]],
    ['by size', { sort: 'size' }, [2, 4, 1, 5]],
  ])('%s', (_, over, expected) => {
    const result = listFiles(files, ratings, { ...DEFAULT_OPTIONS, ...over });
    expect(result.map((f) => f.inode_id)).toEqual(expected);
    expect(files[0].inode_id).toBe(1);
  });
});

describe('folder browsing', () => {
  const at = (id: number, name: string, path: string) => ({ ...entry(id, name), path });
  const tree = [
    at(1, 'root.txt', ''),
    at(2, 'one.jpg', 'photos'),
    at(3, 'two.jpg', 'photos/2024'),
    at(4, 'old.jpg', 'photos-old'),
    at(5, 'binned.jpg', '.Trashes/501'),
    at(6, 'index.db', '.Spotlight-V100'),
  ];
  const likely = new Map<number, ProbabilityTier>([[3, 'High']]);
  const view = (folder: string, over: Partial<ListOptions> = {}) => {
    const result = browse(tree, likely, { ...DEFAULT_OPTIONS, ...over }, folder);
    return {
      folders: result.folders.map((f) => `${f.path}:${f.files.length}:${f.likely}`),
      files: result.files.map((f) => f.inode_id),
    };
  };

  it('shows subfolders with counts, then the files of this folder', () => {
    expect(view('')).toEqual({
      folders: ['.Trashes:1:0', 'photos:2:1', 'photos-old:1:0'],
      files: [1],
    });
    expect(view('photos')).toEqual({ folders: ['photos/2024:1:1'], files: [2] });
  });

  it('lists every match below the folder while searching', () => {
    expect(view('photos', { query: 'jpg' })).toEqual({ folders: [], files: [3, 2] });
  });

  it('keeps system folders hidden until asked and names the Trash', () => {
    expect(view('', { showHidden: true }).folders).toContain('.Spotlight-V100:1:0');
    expect(folderLabel('.Trashes')).toBe('Trash');
    expect(folderLabel('photos')).toBe('photos');
  });
});
