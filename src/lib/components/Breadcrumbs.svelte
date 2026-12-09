<script lang="ts">
import { folderLabel } from '$lib/utils/files';

const { folder, root, onopen }: { folder: string; root: string; onopen: (folder: string) => void } =
  $props();

const crumbs = $derived(
  folder
    ? folder.split('/').map((name, i, all) => ({ name, path: all.slice(0, i + 1).join('/') }))
    : []
);
</script>

<nav class="crumbs" aria-label="Folder path">
  <button type="button" disabled={!folder} onclick={() => onopen('')}>{root}</button>
  {#each crumbs as crumb, i (crumb.path)}
    <span aria-hidden="true">›</span>
    <button type="button" disabled={i === crumbs.length - 1} onclick={() => onopen(crumb.path)}>
      {folderLabel(crumb.name)}
    </button>
  {/each}
</nav>

<style>
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--color-border);
    flex-shrink: 0;
    font-family: var(--font-family);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  button {
    background: none;
    border: none;
    padding: 0 var(--space-1);
    font: inherit;
    color: var(--color-text-secondary);
    cursor: pointer;
  }

  button:disabled {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
    cursor: default;
  }

  button:focus-visible {
    outline: 2px solid var(--color-accent-primary);
  }
</style>
