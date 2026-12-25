<script lang="ts">
  import { t, th, tn, tb } from "../lib/i18n.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import EmptyState from "../components/EmptyState.svelte";
  import Icon from "../components/Icon.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import { SvelteSet } from "svelte/reactivity";
  import VerifyBadge from "../components/VerifyBadge.svelte";
  import LibraryDetails from "../components/LibraryDetails.svelte";
  import WhoUsesButton from "../components/WhoUsesButton.svelte";
  import type * as api from "../lib/api";
  import { folderName, formatBytes, formatCount, formatDate, formatDuration, shortPath } from "../lib/format";
  import { preview, revealLabel, reviewPaths, showInFileManager, ui } from "../lib/app.svelte";
  import { allCopiesSelected, copiesToRemove, duplicateFinder, duplicateOptions as options, findDuplicates, removableCopies as removable } from "../lib/finders.svelte";
  import { needsVerify } from "../lib/verify";

  const selected = duplicateFinder.selected;
  const { result: report, running, progress, error } = $derived(duplicateFinder.state);

  $effect(() => {
    if (!options.root && ui.home) options.root = ui.home;
  });

  async function choose() {
    const picked = await open({ directory: true, multiple: false, title: t("Folder to search for duplicates") });
    if (typeof picked === "string") options.root = picked;
  }

  function keepOldest() {
    selected.clear();
    for (const path of copiesToRemove(report?.groups ?? [])) selected.add(path);
  }

  /** Groups drawn at a time: thousands of them would make the page slow. */
  const PAGE = 200;
  let shown = $state(PAGE);
  $effect(() => {
    if (running) shown = PAGE;
  });
  const hidden = $derived(Math.max(0, (report?.groups.length ?? 0) - shown));

  /** DLL files whose details are open. */
  const detailed = new SvelteSet<string>();

  function toggleDetails(path: string) {
    if (detailed.has(path)) detailed.delete(path);
    else detailed.add(path);
  }

  function toggle(path: string) {
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
  }

  const totalRemovable = $derived(report?.groups.reduce((s, g) => s + removable(g), 0) ?? 0);

  // Never let every copy of a group be selected: one must always remain.
  const noneLeft = $derived(allCopiesSelected(report?.groups ?? [], selected));
  const selectedSize = $derived(
    report?.groups.reduce((s, g) => s + g.files.filter((f) => selected.has(f.path)).length * g.size, 0) ?? 0,
  );

  function progressText(p: api.DuplicateProgress): string {
    if (p.phase === "scan") return tn(p.done, "Scanning… {count} file", "Scanning… {count} files", { count: formatCount(p.done) });
    if (p.phase === "partial")
      return t("Comparing… {done} of {total} files", { done: formatCount(p.done), total: formatCount(p.total) });
    return t("Comparing content… {done} of {total}", { done: formatBytes(p.done), total: formatBytes(p.total) });
  }
</script>

<section class="page">
  <header>
    <h1>{t("Duplicates")}</h1>
    <p class="muted">{t("Files with exactly the same content, even if their names differ. Cloud-only files are never downloaded.")}</p>
  </header>

  <div class="controls">
    <span class="mono root" title={options.root}>{folderName(options.root, ui.home) || "—"}</span>
    <button class="btn small" onclick={choose} disabled={running}><Icon name="folder" size={14} /> {t("Change…")}</button>
    <label>
      {t("Larger than")}
      <select bind:value={options.minSize} disabled={running}>
        <option value={100e3}>100 kB</option>
        <option value={1e6}>1 MB</option>
        <option value={10e6}>10 MB</option>
        <option value={100e6}>100 MB</option>
      </select>
    </label>
    <button class="btn" class:primary={!running} onclick={() => (running ? duplicateFinder.cancel() : findDuplicates())} disabled={!options.root}>
      {running ? t("Cancel") : t("Find duplicates")}
    </button>
  </div>

  <PageStatus
    {running}
    start={t("Searching…")}
    end={!report ? "" : report.groups.length === 0 ? t("No duplicates found") : tn(report.groups.length, "{count} group", "{count} groups", { count: formatCount(report.groups.length) })}
  />
  {#if running}<p class="muted">{progress ? progressText(progress) : t("Starting…")}</p>{/if}
  {#if error}<p class="error" role="alert">{tb(error)}</p>{/if}

  {#if report}
    <p class="muted small">
      {tn(report.groups.length, "{count} group", "{count} groups", { count: formatCount(report.groups.length) })} ·
      {t("{size} could be freed", { size: formatBytes(totalRemovable) })} ·
      {tn(report.filesConsidered, "{count} file checked in {time}", "{count} files checked in {time}", { count: formatCount(report.filesConsidered), time: formatDuration(report.durationMs) })}
    </p>
    {#if report.groups.length > 0}
      <div class="row-actions">
        <button class="btn small" onclick={keepOldest}>{t("Select all but the oldest copy")}</button>
        <button class="btn small ghost" onclick={() => selected.clear()}>{t("Clear selection")}</button>
      </div>
      <div class="groups">
        {#each report.groups.slice(0, shown) as group (group.hash + group.files[0].path)}
          <section class="card group">
            <h2>
              <span>{group.files.length} × {formatBytes(group.size)}</span>
              {#if removable(group) > 0}<span class="muted small">{t("{size} could be freed", { size: formatBytes(removable(group)) })}</span>{/if}
            </h2>
            <ul>
              {#each group.files as file, i (file.path)}
                <li>
                  {#if needsVerify(file.path)}
                    <span class="no-check"></span>
                  {:else}
                    <input type="checkbox" checked={selected.has(file.path)} onchange={() => toggle(file.path)} aria-label={t("Select {path}", { path: file.path })} />
                  {/if}
                  <span class="file">
                    <span class="mono path" title={file.path}>{shortPath(file.path, ui.home)}</span>
                    {#if needsVerify(file.path)}
                      <VerifyBadge />
                      <WhoUsesButton path={file.path} open={detailed.has(file.path)} controls="dll-{group.hash}-{i}" onToggle={() => toggleDetails(file.path)} />
                    {/if}
                  </span>
                  {#if i === 0}<span class="badge safe">{t("oldest")}</span>{/if}
                  <span class="muted small">{formatDate(file.mtime)}</span>
                  <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {file.path}" onclick={() => showInFileManager(file.path)}>
                    <Icon name="reveal" size={14} />
                  </button>
                </li>
                {#if detailed.has(file.path)}
                  <li><LibraryDetails paths={[file.path]} id="dll-{group.hash}-{i}" /></li>
                {/if}
              {/each}
            </ul>
          </section>
        {/each}
      </div>
      {#if hidden > 0}
        <div class="row-actions more">
          <button class="btn small" onclick={() => (shown += PAGE)}>{t("Show more")}</button>
          <span class="muted small">
            {tn(hidden, "{count} more group is not shown.", "{count} more groups are not shown.", { count: formatCount(hidden) })}
            {t("The totals and “Select all but the oldest copy” cover every group.")}
          </span>
        </div>
      {/if}
      <div class="bar card">
        <span>
          {@html th(selected.size === 1 ? "<strong>{count}</strong> file selected · <strong>{size}</strong>" : "<strong>{count}</strong> files selected · <strong>{size}</strong>", { count: formatCount(selected.size), size: formatBytes(selectedSize) })}
          {#if noneLeft}<span class="warn"> · {t("keep at least one copy of each file")}</span>{/if}
        </span>
        <button class="btn primary" disabled={selected.size === 0 || noneLeft || preview.loading} onclick={() => reviewPaths([...selected], "duplicates")}>
          {t("Review & remove…")}
        </button>
      </div>
    {:else}
      <EmptyState icon="check" heading={t("No duplicates found")} body={t("Try a smaller size or another folder.")} />
    {/if}
  {:else if !running && !error}
    <EmptyState icon="copy" heading={t("Find files you have more than once")} body={t("Choose a folder, then press Find duplicates. You decide which copies to remove, and one copy always stays.")} />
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

  .more {
    align-items: center;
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

  .group li > :global(.details) {
    flex: 1;
    min-width: 0;
  }

  .no-check {
    width: 15px;
    flex-shrink: 0;
  }

  .file {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (max-width: 900px) {
    /* Little room: show the whole path on more lines instead of cutting off the name. */
    .file {
      flex-direction: column;
      align-items: flex-start;
      gap: 2px;
    }

    .group .path {
      white-space: normal;
      overflow-wrap: anywhere;
    }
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
