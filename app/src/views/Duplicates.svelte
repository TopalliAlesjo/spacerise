<script lang="ts">
  import { t, th, tb } from "../lib/i18n.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { SvelteSet } from "svelte/reactivity";
  import Icon from "../components/Icon.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatCount, formatDate, formatDuration, shortPath } from "../lib/format";
  import { preview, revealLabel, reviewPaths, ui } from "../lib/app.svelte";

  let root = $state("");
  let minSize = $state(1e6);
  let report = $state<api.DuplicateReport | null>(null);
  let running = $state(false);
  let progress = $state<api.DuplicateProgress | null>(null);
  let error = $state("");
  const selected = new SvelteSet<string>();

  $effect(() => {
    if (!root && ui.home) root = ui.home;
  });

  async function choose() {
    const picked = await open({ directory: true, multiple: false, title: t("Folder to search for duplicates") });
    if (typeof picked === "string") root = picked;
  }

  async function find() {
    running = true;
    error = "";
    report = null;
    progress = null;
    selected.clear();
    try {
      report = await api.duplicates(root, minSize, (p) => (progress = p));
    } catch (e) {
      const message = api.errorMessage(e);
      if (message !== "cancelled") error = message;
    } finally {
      running = false;
    }
  }

  /** Selects every copy except the oldest of each group. */
  function keepOldest() {
    selected.clear();
    for (const group of report?.groups ?? []) {
      group.files.slice(1).forEach((f) => selected.add(f.path));
    }
  }

  function toggle(path: string) {
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
  }

  let seen = preview.cleans;
  $effect(() => {
    if (preview.cleans !== seen) {
      seen = preview.cleans;
      report = null;
      selected.clear();
    }
  });

  // Never let every copy of a group be selected: one must always remain.
  const allCopiesSelected = $derived(
    report?.groups.some((g) => g.files.every((f) => selected.has(f.path))) ?? false,
  );
  const selectedSize = $derived(
    report?.groups.reduce((s, g) => s + g.files.filter((f) => selected.has(f.path)).length * g.size, 0) ?? 0,
  );

  function progressText(p: api.DuplicateProgress): string {
    if (p.phase === "scan") return t("Scanning… {count} files", { count: formatCount(p.done) });
    if (p.phase === "partial")
      return t("Comparing… {done} of {total} files", { done: formatCount(p.done), total: formatCount(p.total) });
    return t("Hashing… {done} of {total}", { done: formatBytes(p.done), total: formatBytes(p.total) });
  }
</script>

<section class="page">
  <header>
    <h1>{t("Duplicates")}</h1>
    <p class="muted">{t("Files with exactly the same content, confirmed with a BLAKE3 hash. Cloud-only files are never downloaded.")}</p>
  </header>

  <div class="controls">
    <span class="mono root" title={root}>{shortPath(root, ui.home) || "—"}</span>
    <button class="btn small" onclick={choose} disabled={running}><Icon name="folder" size={14} /> {t("Change…")}</button>
    <label>
      {t("Larger than")}
      <select bind:value={minSize} disabled={running}>
        <option value={100e3}>100 kB</option>
        <option value={1e6}>1 MB</option>
        <option value={10e6}>10 MB</option>
        <option value={100e6}>100 MB</option>
      </select>
    </label>
    {#if running}
      <button class="btn" onclick={() => api.cancelOperation()}>{t("Cancel")}</button>
    {:else}
      <button class="btn primary" onclick={find} disabled={!root}>{t("Find duplicates")}</button>
    {/if}
  </div>

  {#if running}<p class="muted">{progress ? progressText(progress) : t("Starting…")}</p>{/if}
  {#if error}<p class="error">{tb(error)}</p>{/if}

  {#if report}
    <p class="muted small">
      {t("{groups} groups · {wasted} could be freed · {files} files checked in {time}", { groups: formatCount(report.groups.length), wasted: formatBytes(report.wasted), files: formatCount(report.filesConsidered), time: formatDuration(report.durationMs) })}
    </p>
    {#if report.groups.length > 0}
      <div class="row-actions">
        <button class="btn small" onclick={keepOldest}>{t("Select all but the oldest copy")}</button>
        <button class="btn small ghost" onclick={() => selected.clear()}>{t("Clear selection")}</button>
      </div>
      <div class="groups">
        {#each report.groups as group (group.hash + group.files[0].path)}
          <section class="card group">
            <h2>
              <span>{group.files.length} × {formatBytes(group.size)}</span>
              <span class="muted small">{t("{size} wasted", { size: formatBytes(group.wasted) })}</span>
            </h2>
            <ul>
              {#each group.files as file, i (file.path)}
                <li>
                  <input type="checkbox" checked={selected.has(file.path)} onchange={() => toggle(file.path)} aria-label={t("Select {path}", { path: file.path })} />
                  <span class="mono path" title={file.path}>{shortPath(file.path, ui.home)}</span>
                  {#if i === 0}<span class="badge safe">{t("oldest")}</span>{/if}
                  <span class="muted small">{formatDate(file.mtime)}</span>
                  <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {file.path}" onclick={() => api.revealPath(file.path)}>
                    <Icon name="reveal" size={14} />
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
      <div class="bar card">
        <span>
          {@html th("<strong>{count}</strong> selected · <strong>{size}</strong>", { count: selected.size, size: formatBytes(selectedSize) })}
          {#if allCopiesSelected}<span class="warn"> · {t("keep at least one copy of each file")}</span>{/if}
        </span>
        <button class="btn primary" disabled={selected.size === 0 || allCopiesSelected} onclick={() => reviewPaths([...selected])}>
          {t("Review & remove…")}
        </button>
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

  header p,
  p {
    margin: 0;
  }

  header p {
    margin-top: 4px;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .controls label {
    display: flex;
    align-items: center;
    gap: 8px;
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

  .small {
    font-size: 12px;
  }

  .row-actions {
    display: flex;
    gap: 8px;
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .group h2 {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding: 10px 14px 4px;
    font-size: 14px;
  }

  .group ul {
    list-style: none;
    margin: 0;
    padding: 0 6px 8px;
  }

  .group li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
    border-radius: 6px;
  }

  .group li:hover {
    background: var(--surface-2);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .warn {
    color: var(--review);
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
