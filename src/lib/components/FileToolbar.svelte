<script lang="ts">
import type { FileKind, ListOptions, SortKey } from '$lib/utils/files';

let { options = $bindable() }: { options: ListOptions } = $props();

const KINDS: [FileKind | 'all', string][] = [
  ['all', 'All'],
  ['image', 'Images'],
  ['video', 'Video'],
  ['audio', 'Audio'],
  ['doc', 'Documents'],
  ['other', 'Other'],
];

function set(patch: Partial<ListOptions>): void {
  options = { ...options, ...patch };
}
</script>

<div class="toolbar" role="toolbar" aria-label="Filter deleted files">
  <div class="chips" role="group" aria-label="File type">
    {#each KINDS as [kind, label] (kind)}
      <button
        type="button"
        class="chip"
        class:chip--on={options.kind === kind}
        aria-pressed={options.kind === kind}
        onclick={() => set({ kind })}
      >
        {label}
      </button>
    {/each}
  </div>

  <div class="controls">
    <input
      class="search"
      type="search"
      placeholder="Search by name"
      aria-label="Search by name"
      value={options.query}
      oninput={(e) => set({ query: e.currentTarget.value })}
    />
    <label>
      Sort
      <select value={options.sort} onchange={(e) => set({ sort: e.currentTarget.value as SortKey })}>
        <option value="chance">Best chance</option>
        <option value="name">Name</option>
        <option value="size">Largest</option>
      </select>
    </label>
    <label>
      <input
        type="checkbox"
        checked={options.likelyOnly}
        onchange={(e) => set({ likelyOnly: e.currentTarget.checked })}
      />
      Likely only
    </label>
    <label>
      <input
        type="checkbox"
        checked={options.showHidden}
        onchange={(e) => set({ showHidden: e.currentTarget.checked })}
      />
      Show hidden
    </label>
  </div>
</div>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--color-border);
    flex-shrink: 0;
    font-family: var(--font-family);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .chips,
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .controls {
    gap: var(--space-4);
  }

  .controls label {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    white-space: nowrap;
  }

  .chip {
    padding: var(--space-1) var(--space-3);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-pill);
    background: none;
    color: var(--color-text-secondary);
    font: inherit;
    cursor: pointer;
  }

  .chip--on {
    background: var(--color-bg-surface-2);
    color: var(--color-text-primary);
    border-color: var(--color-accent-primary);
  }

  .chip:focus-visible {
    outline: 2px solid var(--color-accent-primary);
    outline-offset: 1px;
  }

  .search {
    flex: 1;
    min-width: 160px;
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-pill);
    background: var(--color-bg-layer);
    color: var(--color-text-primary);
    font: inherit;
  }
</style>
