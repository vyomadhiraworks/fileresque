<script lang="ts">
import type { DeletedFileEntry, ProbabilityTier } from '$lib/types';
import { type FolderRow, displayName, fileKind, folderLabel } from '$lib/utils/files';
import { formatBytes } from '$lib/utils/format';
import { FileText, Folder, HelpCircle, Image, Music, Video } from 'lucide-svelte';

const {
  files = [],
  onrowclick,
  selectedInode = null,
  ratings = new Map(),
  total = files.length,
  folders = [],
  onfolderclick,
  showPaths = false,
  checked = new Set(),
  oncheck,
}: {
  files?: DeletedFileEntry[];
  onrowclick?: (file: DeletedFileEntry) => void;
  selectedInode?: number | null;
  ratings?: ReadonlyMap<number, ProbabilityTier>;
  /** Number of files before filtering. */
  total?: number;
  /** Subfolders, listed above the files. */
  folders?: FolderRow[];
  onfolderclick?: (path: string) => void;
  /** Show each file's folder, for results gathered from several folders. */
  showPaths?: boolean;
  /** Ids of the files picked for recovery. */
  checked?: ReadonlySet<number>;
  oncheck?: (files: DeletedFileEntry[], on: boolean) => void;
} = $props();

// ── Virtual list state ───────────────────────────────────────────────────────

const ROW_HEIGHT = 40;
const BUFFER_ROWS = 15;

// biome-ignore lint/style/useConst: bind:this reassigns containerEl at runtime; Biome cannot see Svelte template bindings
let containerEl: HTMLElement | null = $state(null);
let containerHeight = $state(400);
// biome-ignore lint/style/useConst: reassigned in the onscroll handler below
let scrollTop = $state(0);

$effect(() => {
  if (!containerEl) return;
  const ro = new ResizeObserver(([entry]) => {
    containerHeight = entry.contentRect.height;
  });
  ro.observe(containerEl);
  return () => ro.disconnect();
});

const rowCount = $derived(folders.length + files.length);
const visibleStart = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - BUFFER_ROWS));
const visibleEnd = $derived(
  Math.min(rowCount, Math.ceil((scrollTop + containerHeight) / ROW_HEIGHT) + BUFFER_ROWS)
);
const visibleFolders = $derived(folders.slice(visibleStart, visibleEnd));
const visibleFiles = $derived(
  files.slice(Math.max(0, visibleStart - folders.length), Math.max(0, visibleEnd - folders.length))
);
const totalHeight = $derived(rowCount * ROW_HEIGHT);
const offsetTop = $derived(visibleStart * ROW_HEIGHT);

// ── Picking ──────────────────────────────────────────────────────────────────

/** Everything listed, including what sits inside the listed folders. */
const listed = $derived(folders.flatMap((dir) => dir.files).concat(files));

function pickState(group: DeletedFileEntry[]): { all: boolean; some: boolean } {
  const picked = group.filter((file) => checked.has(file.inode_id)).length;
  return { all: picked > 0 && picked === group.length, some: picked > 0 && picked < group.length };
}

// ── Helpers ──────────────────────────────────────────────────────────────────

const CHANCE: Record<ProbabilityTier, string> = {
  High: 'Likely',
  Medium: 'Maybe',
  Low: 'Unlikely',
};
</script>

{#snippet pick(group: DeletedFileEntry[], label: string)}
  {@const state = pickState(group)}
  <input
    class="file-table__check"
    type="checkbox"
    aria-label={label}
    checked={state.all}
    indeterminate={state.some}
    onchange={(e) => oncheck?.(group, e.currentTarget.checked)}
  />
{/snippet}

<div class="file-table" aria-label="Deleted files">
  {#if rowCount === 0}
    <div class="file-table__empty" role="status">
      <p class="file-table__empty-text">
        {total > 0 ? 'No files match these filters.' : 'Scan a disk to see deleted files.'}
      </p>
    </div>
  {:else}
    <!-- Column headers -->
    <div class="file-table__line file-table__line--header">
      {@render pick(listed, 'Select everything listed')}
      <div class="file-table__header" role="row" aria-label="Column headers">
        <span class="col col--icon" aria-hidden="true"></span>
        <span class="col col--name">Name</span>
        <span class="col col--size">Size</span>
        <span class="col col--chance" title="Estimate from free space and the start of the file">
          Recovery
        </span>
      </div>
    </div>

    <!-- Virtual scroll container -->
    <div
      class="file-table__scroll"
      role="grid"
      aria-rowcount={rowCount}
      bind:this={containerEl}
      onscroll={(e) => {
        scrollTop = (e.currentTarget as HTMLElement).scrollTop;
      }}
    >
      <!-- Full-height spacer keeps scrollbar accurate -->
      <div class="file-table__spacer" style="height: {totalHeight}px;">
        <!-- Rendered rows shifted to scroll position -->
        <div class="file-table__rows" style="transform: translateY({offsetTop}px);">
          {#each visibleFolders as dir, i (dir.path)}
            <div class="file-table__line">
              {@render pick(dir.files, `Select folder ${folderLabel(dir.name)}`)}
              <button
                class="file-table__row file-table__row--folder"
              style="height: {ROW_HEIGHT}px;"
              type="button"
              role="row"
              aria-rowindex={visibleStart + i + 1}
              onclick={() => onfolderclick?.(dir.path)}
            >
              <span class="col col--icon" aria-hidden="true">
                <Folder size={14} strokeWidth={1.5} />
              </span>
              <span class="col col--name" title={dir.name}>{folderLabel(dir.name)}</span>
              <span class="col col--size">
                {dir.files.length.toLocaleString()} file{dir.files.length === 1 ? '' : 's'}
              </span>
              <span class="col col--chance" data-tier={dir.likely ? 'High' : undefined}>
                {dir.likely ? `${dir.likely.toLocaleString()} likely` : '—'}
              </span>
            </button>
            </div>
          {/each}
          {#each visibleFiles as file, i (file.inode_id)}
            {@const kind = fileKind(file.name)}
            {@const rowIndex = Math.max(visibleStart, folders.length) + i + 1}
            {@const tier = ratings.get(file.inode_id)}
            <div class="file-table__line">
              {@render pick([file], `Select ${displayName(file)}`)}
              <button
              class="file-table__row"
              class:file-table__row--selected={file.inode_id === selectedInode}
              style="height: {ROW_HEIGHT}px;"
              type="button"
              role="row"
              aria-rowindex={rowIndex}
              aria-selected={file.inode_id === selectedInode}
              onclick={() => onrowclick?.(file)}
            >
              <span class="col col--icon" aria-hidden="true">
                {#if kind === 'image'}
                  <Image size={14} strokeWidth={1.5} />
                {:else if kind === 'video'}
                  <Video size={14} strokeWidth={1.5} />
                {:else if kind === 'audio'}
                  <Music size={14} strokeWidth={1.5} />
                {:else if kind === 'doc'}
                  <FileText size={14} strokeWidth={1.5} />
                {:else}
                  <HelpCircle size={14} strokeWidth={1.5} />
                {/if}
              </span>
              <span class="col col--name" title={file.name ?? undefined}>
                {displayName(file)}
                {#if showPaths && file.path}
                  <span class="col__path">in {file.path}</span>
                {/if}
              </span>
              <span class="col col--size">{formatBytes(file.size_bytes)}</span>
              <span class="col col--chance" data-tier={tier}>{tier ? CHANCE[tier] : '—'}</span>
            </button>
            </div>
          {/each}
        </div>
      </div>
    </div>

    <div class="file-table__footer" aria-live="polite">
      {#if folders.length > 0}
        {folders.length.toLocaleString()} folder{folders.length === 1 ? '' : 's'},
        {files.length.toLocaleString()} file{files.length === 1 ? '' : 's'} here
      {:else if files.length === total}
        {total.toLocaleString()} file{total === 1 ? '' : 's'} found
      {:else}
        Showing {files.length.toLocaleString()} of {total.toLocaleString()} files
      {/if}
    </div>
  {/if}
</div>

<style>
  .file-table {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    contain: layout;
  }

  /* ── Empty state ─────────────────────────────────────────── */
  .file-table__empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    flex: 1;
    padding: var(--space-12);
    color: var(--color-text-secondary);
  }

  .file-table__empty-text {
    font-family: var(--font-family);
    font-size: var(--font-size-md);
    color: var(--color-text-secondary);
    margin: 0;
  }

  /* ── Column layout ───────────────────────────────────────── */
  .file-table__header,
  .file-table__row {
    display: grid;
    grid-template-columns: 28px 1fr 80px 80px;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
  }

  .file-table__line {
    display: flex;
    align-items: center;
    border-bottom: 1px solid var(--color-border);
  }

  .file-table__line--header {
    flex-shrink: 0;
  }

  .file-table__check {
    flex-shrink: 0;
    margin: 0 0 0 var(--space-3);
    accent-color: var(--color-accent-primary);
  }

  .file-table__header {
    flex: 1;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    height: 32px;
  }

  /* ── Scroll container ────────────────────────────────────── */
  .file-table__scroll {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    position: relative;
    /* Smooth scrolling on macOS */
    -webkit-overflow-scrolling: touch;
  }

  .file-table__spacer {
    position: relative;
    width: 100%;
  }

  .file-table__rows {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    will-change: transform;
  }

  /* ── Row ─────────────────────────────────────────────────── */
  .file-table__row {
    flex: 1;
    min-width: 0;
    background: none;
    border: none;
    cursor: pointer;
    text-align: left;
    color: var(--color-text-dim);
    font-family: var(--font-family);
    font-size: var(--font-size-sm);
    contain: layout style;
  }

  .file-table__row:hover {
    background: var(--color-bg-layer);
  }

  .file-table__row--selected {
    background: var(--color-bg-surface-2);
    color: var(--color-text-primary);
  }

  .file-table__row:focus-visible {
    outline: 2px solid var(--color-accent-primary);
    outline-offset: -2px;
  }

  /* ── Columns ─────────────────────────────────────────────── */
  .col--icon {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--color-text-secondary);
  }

  .col--name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
  }

  .col__path {
    margin-left: var(--space-2);
    color: var(--color-text-secondary);
  }

  .file-table__row--folder .col--name {
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-primary);
  }

  .col--size,
  .col--chance {
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    white-space: nowrap;
  }

  .col--chance[data-tier='High'] {
    /* Darkened: the success fill colour is too light for small text. */ color: color-mix(in srgb, var(--color-success) 70%, black);
    font-weight: var(--font-weight-semibold);
  }

  .col--chance[data-tier='Medium'] {
    color: var(--color-warning);
  }

  /* ── Footer ──────────────────────────────────────────────── */
  .file-table__footer {
    height: 28px;
    display: flex;
    align-items: center;
    padding: 0 var(--space-3);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    border-top: 1px solid var(--color-border);
    flex-shrink: 0;
  }
</style>
