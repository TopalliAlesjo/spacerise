<script lang="ts">
  import { t, th, tb } from "../lib/i18n.svelte";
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
    <h1>{t("Large & old files")}</h1>
    <p class="muted">{t("Nothing here is selected for you: these may be files you still want. Review each one.")}</p>
  </header>

  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={tab === "large"} class:active={tab === "large"} onclick={() => switchTab("large")}>{t("Large files")}</button>
    <button role="tab" aria-selected={tab === "old"} class:active={tab === "old"} onclick={() => switchTab("old")}>{t("Old files")}</button>
  </div>

  <div class="controls">
    {#if tab === "large"}
      <label>
        {t("At least")}
        <select bind:value={minLarge}>
          <option value={100e6}>100 MB</option>
          <option value={500e6}>500 MB</option>
          <option value={1e9}>1 GB</option>
          <option value={5e9}>5 GB</option>
        </select>
      </label>
      <label>
        {t("Type")}
        <select bind:value={onlyType}>
          <option value={null}>{t("All files")}</option>
          {#each api.FILE_TYPES as ft (ft.id)}<option value={ft.id}>{t(ft.label)}</option>{/each}
        </select>
      </label>
      <span class="muted small">{t("Uses the last scan, or scans your home folder.")}</span>
    {:else}
      <label>
        {t("Not used for")}
        <select bind:value={months}>
          <option value={3}>{t("3 months")}</option>
          <option value={6}>{t("6 months")}</option>
          <option value={12}>{t("1 year")}</option>
          <option value={24}>{t("2 years")}</option>
        </select>
      </label>
      <span class="muted small">{t("In Downloads and Desktop. “Last used” is approximate on some systems.")}</span>
    {/if}
    {#if running}
      <button class="btn" onclick={() => api.cancelOperation()}>{t("Cancel")}</button>
    {:else}
      <button class="btn primary" onclick={find}>{t("Find")}</button>
    {/if}
  </div>

  {#if running}
    <p class="muted">
      {t("Searching…")}
      {#if progress}{t("{count} files scanned", { count: formatCount(progress.files) })}{/if}
    </p>
  {/if}
  {#if error}<p class="error">{tb(error)}</p>{/if}

  {#if result}
    <p class="muted small">
      {t("{count} files in {folders}", { count: formatCount(result.files.length), folders: result.roots.map((r) => shortPath(r, ui.home)).join(", ") })}
    </p>
    {#if result.files.length > 0}
      <FileTable
        files={result.files}
        {selected}
        dateOf={(f) => (tab === "old" ? f.lastUsed : f.mtime)}
        dateLabel={tab === "old" ? t("Last used") : t("Modified")}
      />
      <div class="bar card">
        <span>{@html th("<strong>{count}</strong> selected · <strong>{size}</strong>", { count: selected.size, size: formatBytes(selectedSize) })}</span>
        <button class="btn primary" disabled={selected.size === 0} onclick={() => reviewPaths([...selected])}>{t("Review & remove…")}</button>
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
