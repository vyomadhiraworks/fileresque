<script lang="ts">
import Breadcrumbs from '$lib/components/Breadcrumbs.svelte';
import Button from '$lib/components/Button.svelte';
import {
  DiskList,
  ErrorBoundary,
  FileTable,
  FileToolbar,
  ProbabilityPanel,
  RecoveryModal,
} from '$lib/components/index.js';
import type { DeletedFileEntry, DiskDisconnectedEvent, DiskInfo } from '$lib/types';
import type { ProbabilityReport, ProbabilityTier } from '$lib/types';
import { DEFAULT_OPTIONS, browse } from '$lib/utils/files';
import { formatBytes } from '$lib/utils/format';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { HardDriveDownload, ScanLine, X } from 'lucide-svelte';
import { onDestroy, untrack } from 'svelte';

// ── App-level state machine ──────────────────────────────────────────────────

type AppState = 'idle' | 'scanning' | 'complete' | 'error';

let appState = $state<AppState>('idle');
let selectedDisk = $state<DiskInfo | null>(null);
// Raw: tens of thousands of entries, replaced in batches and never mutated.
let files = $state.raw<DeletedFileEntry[]>([]);
let ratings = $state.raw(new Map<number, ProbabilityTier>());
let ratedCount = $state(0);
let rating = $state(false);
// biome-ignore lint/style/useConst: reassigned through bind:options; Biome cannot see template bindings
let options = $state.raw({ ...DEFAULT_OPTIONS });
let folder = $state('');
let filesFound = $state(0);
let scanError = $state<string | null>(null);
let scanDurationMs = $state<number | null>(null);

// ── Probability assessment state (P3-T02) ────────────────────────────────────

let selectedFile = $state<DeletedFileEntry | null>(null);
let probReport = $state<ProbabilityReport | null>(null);
let probLoading = $state(false);
let probError = $state<string | null>(null);
/** Monotonic token: ignore stale assessments when rows are clicked quickly. */
let probRequestId = 0;

// ── Recovery flow state (P4-T03) ──────────────────────────────────────────────

let recoverOpen = $state(false);
let recoverDest = $state<string | null>(null);
let recoverList = $state.raw<DeletedFileEntry[]>([]);
let recoverBase = $state('');
// Picks survive folder and filter changes; the bar below always shows the total.
let checked = $state.raw(new Set<number>());

// Sorting by chance waits for all ratings, so rows do not jump while they arrive
// and the whole list is not re-sorted after every batch.
const view = $derived(
  browse(
    files,
    ratings,
    rating && options.sort === 'chance' ? { ...options, sort: 'found' } : options,
    folder
  )
);
const likelyCount = $derived([...ratings.values()].filter((t) => t === 'High').length);

// A filter or folder change that hides the open file also closes it, so Recover never acts
// on a row that is not listed. Only `options` and `folder` are tracked: a new rating must not
// close the panel that explains it.
$effect(() => {
  options;
  folder;
  untrack(() => {
    if (selectedFile && !view.files.includes(selectedFile)) resetProbability();
  });
});

const checkedFiles = $derived(files.filter((file) => checked.has(file.inode_id)));
const checkedBytes = $derived(checkedFiles.reduce((sum, file) => sum + file.size_bytes, 0));

function setChecked(group: DeletedFileEntry[], on: boolean): void {
  const next = new Set(checked);
  for (const file of group) {
    if (on) next.add(file.inode_id);
    else next.delete(file.inode_id);
  }
  checked = next;
}

// ── Result batching and rating ───────────────────────────────────────────────

const FLUSH_MS = 100;
const RATE_BATCH = 500;
let pending: DeletedFileEntry[] = [];
let flushTimer: ReturnType<typeof setTimeout> | null = null;
/** Bumped when results are discarded, so stale rating batches are dropped. */
let resultsId = 0;

function flushPending(): void {
  if (flushTimer) clearTimeout(flushTimer);
  flushTimer = null;
  if (pending.length === 0) return;
  files = files.concat(pending);
  pending = [];
}

function clearResults(): void {
  if (flushTimer) clearTimeout(flushTimer);
  flushTimer = null;
  pending = [];
  resultsId += 1;
  files = [];
  folder = '';
  checked = new Set();
  ratings = new Map();
  ratedCount = 0;
  rating = false;
}

async function rateFiles(): Promise<void> {
  const id = resultsId;
  const disk = selectedDisk;
  rating = true;
  try {
    for (let from = 0; from < files.length; from += RATE_BATCH) {
      const batch = files.slice(from, from + RATE_BATCH);
      const tiers = await invoke<ProbabilityTier[]>('rate_files', { entries: batch, disk });
      // An empty answer means this disk cannot be rated.
      if (id !== resultsId || !tiers?.length) break;
      const next = new Map(ratings);
      tiers.forEach((tier, i) => next.set(batch[i].inode_id, tier));
      ratings = next;
      ratedCount = from + batch.length;
    }
  } catch {
    // Rows stay unrated; opening a file still reports its own error.
  } finally {
    if (id === resultsId) rating = false;
  }
}

// ── Tauri event listeners ────────────────────────────────────────────────────

type UnlistenFn = () => void;
let unlisteners: UnlistenFn[] = [];

async function attachScanListeners(): Promise<void> {
  unlisteners = await Promise.all([
    listen<DeletedFileEntry>('scan:file_found', ({ payload }) => {
      pending.push(payload);
      flushTimer ??= setTimeout(flushPending, FLUSH_MS);
    }),

    listen<{ files_found: number }>('scan:progress', ({ payload }) => {
      filesFound = payload.files_found;
    }),

    listen<{ total_found: number; duration_ms: number }>('scan:complete', ({ payload }) => {
      filesFound = payload.total_found;
      scanDurationMs = payload.duration_ms;
      appState = 'complete';
      flushPending();
      void rateFiles();
    }),

    listen<{ message: string; recoverable: boolean }>('scan:error', ({ payload }) => {
      scanError = payload.message;
      appState = 'error';
      flushPending();
    }),

    // Source disk pulled mid-scan (P5-T03): surface the friendly reason and
    // stop, so the user is never left staring at a frozen progress bar.
    listen<DiskDisconnectedEvent>('disk:disconnected', ({ payload }) => {
      scanError = payload.message;
      appState = 'error';
      flushPending();
    }),
  ]);
}

function detachScanListeners(): void {
  for (const fn of unlisteners) fn();
  unlisteners = [];
}

onDestroy(() => {
  detachScanListeners();
  clearResults();
});

// ── Actions ──────────────────────────────────────────────────────────────────

function resetProbability(): void {
  selectedFile = null;
  probReport = null;
  probError = null;
  probLoading = false;
  probRequestId += 1;
}

function handleDiskSelect(disk: DiskInfo): void {
  selectedDisk = disk;
  clearResults();
  filesFound = 0;
  scanError = null;
  scanDurationMs = null;
  appState = 'idle';
  resetProbability();
}

async function handleRowClick(file: DeletedFileEntry): Promise<void> {
  if (!selectedDisk) return;
  selectedFile = file;
  probReport = null;
  probError = null;
  probLoading = true;
  const requestId = ++probRequestId;

  try {
    const report = await invoke<ProbabilityReport>('check_probability', {
      entry: file,
      disk: selectedDisk,
    });
    // Drop the result if a newer request superseded this one.
    if (requestId !== probRequestId) return;
    probReport = report;
    // The full check is authoritative over the quick row rating.
    ratings = new Map(ratings).set(file.inode_id, report.tier);
  } catch (err) {
    if (requestId !== probRequestId) return;
    probError = err instanceof Error ? err.message : String(err);
  } finally {
    if (requestId === probRequestId) probLoading = false;
  }
}

async function handleRecoverClick(list: DeletedFileEntry[], base: string): Promise<void> {
  if (list.length === 0 || !selectedDisk) return;
  // Native folder picker first; Ok(None) (user cancelled) → do nothing.
  const dest = await invoke<string | null>('pick_destination_folder');
  if (!dest) return;
  recoverDest = dest;
  recoverList = list;
  recoverBase = base;
  recoverOpen = true;
}

function closeRecovery(): void {
  recoverOpen = false;
}

async function startScan(): Promise<void> {
  if (!selectedDisk || appState === 'scanning') return;
  clearResults();
  filesFound = 0;
  scanError = null;
  scanDurationMs = null;
  appState = 'scanning';
  resetProbability();

  detachScanListeners();
  await attachScanListeners();

  try {
    await invoke('start_scan', { diskId: selectedDisk.id });
  } catch (err) {
    scanError = err instanceof Error ? err.message : String(err);
    appState = 'error';
    detachScanListeners();
  }
}

async function cancelScan(): Promise<void> {
  try {
    await invoke('cancel_scan');
  } catch {
    // cancel is best-effort
  }
}

function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}
</script>

<main class="app-shell">
  <div class="titlebar" data-tauri-drag-region aria-label="FileResque title bar">
    <span class="wordmark" aria-label="FileResque">
      File<strong>Resque</strong>
    </span>
  </div>

  <div class="content">
    <!-- ── Left panel: disk picker ──────────────────────────────── -->
    <aside class="panel panel--left" aria-label="Disk selection">
      <div class="panel__header">
        <span class="panel__title">Disks</span>
      </div>
      <div class="panel__body">
        <ErrorBoundary label="the disk list">
          <DiskList onselect={handleDiskSelect} />
        </ErrorBoundary>
      </div>

      {#if selectedDisk}
        <div class="panel__footer">
          {#if appState === 'scanning'}
            <Button variant="danger" onclick={cancelScan}>
              <X size={14} strokeWidth={1.5} />
              Cancel scan
            </Button>
          {:else if selectedDisk.filesystem === 'Unknown'}
            <!-- Whole physical drives report no format and cannot be read directly (DECISION-021). -->
            <p class="panel__hint" role="status">
              This drive can't be scanned directly. Make an image file of it, then use
              <strong>Open disk image…</strong>
            </p>
          {:else}
            <Button variant="primary" onclick={startScan}>
              <ScanLine size={14} strokeWidth={1.5} />
              Scan {selectedDisk.display_name}
            </Button>
          {/if}
        </div>
      {/if}
    </aside>

    <!-- ── Right panel: results ─────────────────────────────────── -->
    <section class="panel panel--right" aria-label="Scan results">
      <ErrorBoundary label="the scan results">
      {#if appState === 'scanning'}
        <div class="scan-progress" aria-live="polite">
          <div class="scan-progress__bar" role="progressbar" aria-label="Scanning…">
            <div class="scan-progress__fill"></div>
          </div>
          <span class="scan-progress__label">
            Scanning… {filesFound > 0 ? `${filesFound.toLocaleString()} files found` : ''}
          </span>
        </div>
      {:else if appState === 'error'}
        <div class="scan-error" role="alert">
          <p class="scan-error__msg">Scan failed: {scanError}</p>
          <Button variant="secondary" onclick={startScan}>Retry</Button>
        </div>
      {:else if appState === 'complete' && scanDurationMs != null}
        <div class="scan-summary" aria-live="polite">
          <span class="scan-summary__text">
            {files.length.toLocaleString()} deleted file{files.length === 1 ? '' : 's'} found in
            {formatDuration(scanDurationMs)}{#if ratings.size > 0 && !rating}
              · {likelyCount.toLocaleString()} likely recoverable{/if}
          </span>
        </div>
      {/if}

      {#if rating}
        <div class="scan-progress" aria-live="polite">
          <progress
            class="rating-progress"
            max={files.length}
            value={ratedCount}
            aria-label="Checking recoverability"
          ></progress>
          <span class="scan-progress__label">
            Checking recoverability: {ratedCount.toLocaleString()} of
            {files.length.toLocaleString()}
          </span>
        </div>
      {/if}

      {#if files.length > 0}
        <FileToolbar bind:options />
        <Breadcrumbs
          {folder}
          root={selectedDisk?.display_name ?? 'Disk'}
          onopen={(path) => {
            folder = path;
          }}
        />
      {/if}

      <div class="file-table-wrapper">
        <!-- Keyed so each folder starts scrolled to the top. -->
        {#key folder}
          <FileTable
            files={view.files}
            folders={view.folders}
            total={files.length}
            showPaths={options.query.trim() !== ''}
            {ratings}
            selectedInode={selectedFile?.inode_id ?? null}
            onrowclick={handleRowClick}
            {checked}
            oncheck={setChecked}
            onfolderclick={(path) => {
              folder = path;
            }}
          />
        {/key}
      </div>

      {#if appState === 'complete' || selectedFile}
        <ProbabilityPanel
          report={probReport}
          loading={probLoading}
          error={probError}
          fileName={selectedFile ? (selectedFile.name ?? `recovered_${selectedFile.inode_id}`) : null}
        />
      {/if}

      {#if checkedFiles.length > 0}
        <div class="recover-bar">
          <span class="recover-bar__total" aria-live="polite">
            {checkedFiles.length.toLocaleString()} selected · {formatBytes(checkedBytes)}
          </span>
          <Button
            variant="secondary"
            onclick={() => {
              checked = new Set();
            }}
          >
            Clear
          </Button>
          <Button variant="primary" onclick={() => handleRecoverClick(checkedFiles, folder)}>
            <HardDriveDownload size={14} strokeWidth={1.5} />
            Recover selected…
          </Button>
        </div>
      {:else if selectedFile}
        <div class="recover-bar">
          <Button
            variant="primary"
            onclick={() => selectedFile && handleRecoverClick([selectedFile], selectedFile.path ?? '')}
          >
            <HardDriveDownload size={14} strokeWidth={1.5} />
            Recover this file…
          </Button>
        </div>
      {/if}
      </ErrorBoundary>
    </section>
  </div>
</main>

<RecoveryModal
  open={recoverOpen}
  files={recoverList}
  baseFolder={recoverBase}
  disk={selectedDisk}
  destPath={recoverDest}
  onclose={closeRecovery}
/>

<style>
  .app-shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background-color: var(--color-bg-base);
  }

  .titlebar {
    height: var(--titlebar-height);
    background-color: var(--color-bg-base);
    display: flex;
    align-items: center;
    /* 68px = native traffic-light button area on macOS (DECISION-010) */
    padding-left: calc(var(--space-8) + 68px);
    padding-right: var(--space-4);
    -webkit-app-region: drag;
    flex-shrink: 0;
    border-bottom: 1px solid var(--color-border);
  }

  .wordmark {
    /* Clicks fall through to the title bar, so the name drags the window too. */
    pointer-events: none;
    font-family: var(--font-family);
    font-size: var(--font-size-md);
    color: var(--color-text-primary);
    letter-spacing: var(--tracking-tight);
  }

  .wordmark strong {
    /* Amber primary (#FFB020) fails text contrast (1.83:1); use the text-safe
       warm amber so the wordmark reads clearly on the light titlebar. */
    color: var(--color-warning);
    font-weight: var(--font-weight-semibold);
  }

  /* ── Two-panel layout ────────────────────────────────────── */
  .content {
    flex: 1;
    display: grid;
    grid-template-columns: 280px 1fr;
    overflow: hidden;
  }

  .panel {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .panel--left {
    border-right: 1px solid var(--color-border);
    background: var(--color-bg-base);
  }

  .panel--right {
    background: var(--color-bg-base);
  }

  .panel__header {
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--color-border);
    flex-shrink: 0;
  }

  .panel__title {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--color-text-secondary);
  }

  .panel__body {
    flex: 1;
    overflow-y: auto;
    padding: var(--space-3) var(--space-3);
  }

  .panel__footer {
    padding: var(--space-3);
    border-top: 1px solid var(--color-border);
    flex-shrink: 0;
  }

  .panel__hint {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  /* ── Scan progress banner ────────────────────────────────── */
  .scan-progress {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--color-border);
    flex-shrink: 0;
  }

  .scan-progress__bar {
    flex: 1;
    height: 4px;
    background: var(--color-bg-layer);
    border-radius: var(--radius-pill);
    overflow: hidden;
  }

  .scan-progress__fill {
    height: 100%;
    width: 40%;
    background: var(--color-accent-primary);
    border-radius: var(--radius-pill);
    animation: scan-indeterminate 1.4s ease-in-out infinite;
  }

  @keyframes scan-indeterminate {
    0% { transform: translateX(-100%); }
    60% { transform: translateX(250%); }
    100% { transform: translateX(250%); }
  }

  .scan-progress__label {
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    white-space: nowrap;
  }

  .rating-progress {
    flex: 1;
    height: 6px;
    accent-color: var(--color-accent-primary);
  }

  /* ── Scan summary banner ─────────────────────────────────── */
  .scan-summary {
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--color-border);
    flex-shrink: 0;
  }

  .scan-summary__text {
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  /* ── Error banner ────────────────────────────────────────── */
  .scan-error {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--color-border);
    flex-shrink: 0;
    background: color-mix(in srgb, var(--color-danger) 12%, transparent);
  }

  .scan-error__msg {
    font-size: var(--font-size-xs);
    color: var(--color-danger);
    margin: 0;
    flex: 1;
  }

  /* ── File table ──────────────────────────────────────────── */
  .file-table-wrapper {
    flex: 1;
    overflow: hidden;
  }

  .recover-bar__total {
    margin-right: auto;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  /* ── Recover action bar ──────────────────────────────────── */
  .recover-bar {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-top: 1px solid var(--color-border);
    background: var(--color-bg-layer);
    flex-shrink: 0;
  }
</style>
