<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import FileTable from "../components/FileTable.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatCount, shortPath } from "../lib/format";
  import { preview, reviewPaths, ui } from "../lib/app.svelte";

  type Tab = "large" | "old";
  let tab = $state<Tab>("large");
  let minLarge = $state(500e6);
  let onlyType = $state<api.FileType | null>(null);
  let months = $state(6);
  let result = $state<api.FoundFiles | null>(null);
  let running = $state(false);
  let progress = $state<api.ScanProgress | null>(null);
  let error = $state("");
  const selected = new SvelteSet<string>();

  async function find() {
    running = true;
    error = "";
    result = null;
    progress = null;
    selected.clear();
    try {
      result = tab === "large" ? await api.largeFiles(minLarge, 500, onlyType, (p) => (progress = p)) : await api.oldFiles(months, 1e6);
    } catch (e) {
      const message = api.errorMessage(e);
      if (message !== "cancelled") error = message;
    } finally {
      running = false;
    }
  }

  function switchTab(next: Tab) {
    tab = next;
    result = null;
    selected.clear();
  }

  // Results are stale after a clean.
  let seen = preview.cleans;
  $effect(() => {
    if (preview.cleans !== seen) {
      seen = preview.cleans;
      result = null;
      selected.clear();
    }
  });

  const selectedSize = $derived(result ? result.files.filter((f) => selected.has(f.path)).reduce((s, f) => s + f.size, 0) : 0);
</script>

<section class="page">
  <header>
    <h1>Large & old files</h1>
    <p class="muted">Nothing here is selected for you: these may be files you still want. Review each one.</p>
  </header>

  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={tab === "large"} class:active={tab === "large"} onclick={() => switchTab("large")}>Large files</button>
    <button role="tab" aria-selected={tab === "old"} class:active={tab === "old"} onclick={() => switchTab("old")}>Old files</button>
  </div>

  <div class="controls">
    {#if tab === "large"}
      <label>
        At least
        <select bind:value={minLarge}>
          <option value={100e6}>100 MB</option>
          <option value={500e6}>500 MB</option>
          <option value={1e9}>1 GB</option>
          <option value={5e9}>5 GB</option>
        </select>
      </label>
      <label>
        Type
        <select bind:value={onlyType}>
          <option value={null}>All files</option>
          {#each api.FILE_TYPES as t (t.id)}<option value={t.id}>{t.label}</option>{/each}
        </select>
      </label>
      <span class="muted small">Uses the last scan, or scans your home folder.</span>
    {:else}
      <label>
        Not used for
        <select bind:value={months}>
          <option value={3}>3 months</option>
          <option value={6}>6 months</option>
          <option value={12}>1 year</option>
          <option value={24}>2 years</option>
        </select>
      </label>
      <span class="muted small">In Downloads and Desktop. "Last used" is approximate on some systems.</span>
    {/if}
    {#if running}
      <button class="btn" onclick={() => api.cancelOperation()}>Cancel</button>
    {:else}
      <button class="btn primary" onclick={find}>Find</button>
    {/if}
  </div>

  {#if running}
    <p class="muted">
      Searching…
      {#if progress}{formatCount(progress.files)} files scanned{/if}
    </p>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}

  {#if result}
    <p class="muted small">
      {formatCount(result.files.length)} files in {result.roots.map((r) => shortPath(r, ui.home)).join(", ")}
    </p>
    {#if result.files.length > 0}
      <FileTable
        files={result.files}
        {selected}
        dateOf={(f) => (tab === "old" ? f.lastUsed : f.mtime)}
        dateLabel={tab === "old" ? "Last used" : "Modified"}
      />
      <div class="bar card">
        <span><strong>{selected.size}</strong> selected · <strong>{formatBytes(selectedSize)}</strong></span>
        <button class="btn primary" disabled={selected.size === 0} onclick={() => reviewPaths([...selected])}>Review & remove…</button>
      </div>
    {/if}
  {/if}
</section>

<style>
  .page {
    padding: 28px 32px 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 1000px;
  }

  header p {
    margin: 4px 0 0;
  }

  .tabs {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--surface-2);
    width: fit-content;
  }

  .tabs button {
    border: 0;
    background: transparent;
    padding: 5px 14px;
    border-radius: 7px;
    color: var(--text-muted);
    font-weight: 500;
  }

  .tabs button.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .controls label {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .small {
    font-size: 12px;
    margin: 0;
  }

  p {
    margin: 0;
  }

  .error {
    color: var(--danger);
  }

  .bar {
    position: sticky;
    bottom: 12px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 16px;
  }
</style>
