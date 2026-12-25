<script lang="ts">
  // The "Empty folders" tab: choose where to look, tick, and go to the usual review.
  import { t, tb, th, tn } from "../lib/i18n.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import { folderName, formatCount, formatDate, shortPath } from "../lib/format";
  import { preview, revealLabel, reviewPaths, showInFileManager, ui } from "../lib/app.svelte";
  import { emptyFinder, filesOptions as options, findEmptyFolders } from "../lib/finders.svelte";

  const selected = emptyFinder.selected;
  const { result, running, error } = $derived(emptyFinder.state);
  const folders = $derived(result?.folders ?? []);
  const allSelected = $derived(folders.length > 0 && folders.every((f) => selected.has(f.path)));

  async function choose() {
    const picked = await open({ directory: true, multiple: false, title: t("Folder to search for empty folders") });
    if (typeof picked === "string") options.emptyRoot = picked;
  }

  function toggleAll() {
    if (allSelected) selected.clear();
    else folders.forEach((f) => selected.add(f.path));
  }

  function toggle(path: string) {
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
  }
</script>

<div class="controls">
  <span class="mono root" title={options.emptyRoot ?? ui.home}>{folderName(options.emptyRoot ?? ui.home ?? "", ui.home) || "—"}</span>
  <button class="btn small" onclick={choose} disabled={running}><Icon name="folder" size={14} /> {t("Change…")}</button>
  <button class="btn" class:primary={!running} onclick={() => (running ? emptyFinder.cancel() : findEmptyFolders())}>{running ? t("Cancel") : t("Find")}</button>
</div>

{#if running}<p class="muted">{t("Searching…")}</p>{/if}
{#if error}<p class="error" role="alert">{tb(error)}</p>{/if}

{#if result && folders.length > 0}
  <p class="muted small">
    {tn(folders.length, "{count} empty folder in {folder}", "{count} empty folders in {folder}", { count: formatCount(folders.length), folder: folderName(result.root, ui.home) })}
    {#if result.truncated}· {t("There are more: clean these, then search again.")}{/if}
  </p>
  <div class="card table">
    <div class="head">
      <input type="checkbox" checked={allSelected} indeterminate={!allSelected && selected.size > 0} onchange={toggleAll} aria-label={t("Select all folders")} />
      <span>{t("Folder")}</span>
      <span class="num">{t("Modified")}</span>
      <span></span>
    </div>
    <ul>
      {#each folders as folder (folder.path)}
        <li>
          <input type="checkbox" checked={selected.has(folder.path)} onchange={() => toggle(folder.path)} aria-label={t("Select {path}", { path: folder.path })} />
          <span class="where">
            <span class="mono path" title={folder.path}>{shortPath(folder.path, ui.home)}</span>
            {#if folder.folders > 0}
              <span class="muted small">{tn(folder.folders, "with {count} empty folder inside", "with {count} empty folders inside", { count: formatCount(folder.folders) })}</span>
            {/if}
          </span>
          <span class="num muted">{formatDate(folder.modified)}</span>
          <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {folder.path}" onclick={() => showInFileManager(folder.path)}>
            <Icon name="reveal" size={14} />
          </button>
        </li>
      {/each}
    </ul>
  </div>
  <div class="bar card">
    <span>{@html th(selected.size === 1 ? "<strong>{count}</strong> folder selected" : "<strong>{count}</strong> folders selected", { count: formatCount(selected.size) })}</span>
    <button class="btn primary" disabled={selected.size === 0 || preview.loading} onclick={() => reviewPaths([...selected], "empty")}>{t("Review & remove…")}</button>
  </div>
{:else if result}
  <EmptyState icon="check" heading={t("No empty folders")} body={t("Every folder here holds at least one file.")} />
{:else if !running && !error}
  <EmptyState icon="folder" heading={t("Find folders with nothing inside")} body={t("They take no real space, but removing them keeps things tidy. Some apps expect theirs to be there, so check the names.")} />
{/if}

<style>
  .controls {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .root {
    max-width: 360px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 5px 10px;
    border-radius: 8px;
    background: var(--surface-2);
  }

  p {
    margin: 0;
  }

  .small {
    font-size: 12px;
  }

  .error {
    color: var(--danger);
  }

  .table {
    overflow: hidden;
  }

  .head,
  li {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) 110px 34px;
    align-items: center;
    gap: 10px;
    padding: 6px 14px;
  }

  .head {
    border-bottom: 1px solid var(--border);
    font-size: 12px;
    color: var(--text-muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    max-height: max(200px, calc(100vh - 330px));
    overflow-y: auto;
  }

  li {
    content-visibility: auto;
    contain-intrinsic-height: auto 40px;
  }

  li:hover {
    background: var(--surface-2);
  }

  .where {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .path {
    overflow-wrap: anywhere;
  }

  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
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
