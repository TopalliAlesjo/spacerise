<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  // Selectable list of files with size, date and "show in file manager".
  import { SvelteSet } from "svelte/reactivity";
  import Icon from "./Icon.svelte";
  import type * as api from "../lib/api";
  import { formatBytes, formatDate, shortPath } from "../lib/format";
  import { revealLabel, showInFileManager, ui } from "../lib/app.svelte";
  import { needsVerify } from "../lib/verify";
  import VerifyBadge from "./VerifyBadge.svelte";
  import LibraryDetails from "./LibraryDetails.svelte";
  import WhoUsesButton from "./WhoUsesButton.svelte";

  const uid = $props.id();
  const detailed = new SvelteSet<string>();

  function toggleDetails(path: string) {
    if (detailed.has(path)) detailed.delete(path);
    else detailed.add(path);
  }

  let {
    files,
    selected,
    dateOf,
    dateLabel,
  }: {
    files: api.FoundFile[];
    selected: SvelteSet<string>;
    dateOf: (f: api.FoundFile) => number | null;
    dateLabel: string;
  } = $props();

  // DLL files are listed but can never be selected.
  const selectable = $derived(files.filter((f) => !needsVerify(f.path)));
  const allSelected = $derived(selectable.length > 0 && selectable.every((f) => selected.has(f.path)));

  function toggleAll() {
    if (allSelected) selectable.forEach((f) => selected.delete(f.path));
    else selectable.forEach((f) => selected.add(f.path));
  }

  function toggle(path: string) {
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
  }
</script>

<div class="card table">
  <div class="head">
    <input type="checkbox" checked={allSelected} disabled={selectable.length === 0} onchange={toggleAll} aria-label={t("Select all files")} />
    <span>{t("File")}</span>
    <span class="num">{t("Size")}</span>
    <span class="num">{dateLabel}</span>
    <span></span>
  </div>
  <ul>
    {#each files as file, i (file.path)}
      <li>
        {#if needsVerify(file.path)}
          <span></span>
          <span class="verify">
            <span class="mono path" title={file.path}>{shortPath(file.path, ui.home)}</span>
            <VerifyBadge />
            <WhoUsesButton path={file.path} open={detailed.has(file.path)} controls="{uid}-{i}" onToggle={() => toggleDetails(file.path)} />
          </span>
        {:else}
          <input type="checkbox" checked={selected.has(file.path)} onchange={() => toggle(file.path)} aria-label={t("Select {path}", { path: file.path })} />
          <span class="mono path" title={file.path}>{shortPath(file.path, ui.home)}</span>
        {/if}
        <span class="num strong">{formatBytes(file.size)}</span>
        <span class="num muted">{formatDate(dateOf(file))}</span>
        <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {file.path}" onclick={() => showInFileManager(file.path)}>
          <Icon name="reveal" size={14} />
        </button>
        {#if detailed.has(file.path)}
          <div class="wide"><LibraryDetails paths={[file.path]} id="{uid}-{i}" /></div>
        {/if}
      </li>
    {/each}
  </ul>
</div>

<style>
  .table {
    overflow: hidden;
  }

  .head,
  li {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) 80px 110px 34px;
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
    max-height: calc(100vh - 300px);
    overflow-y: auto;
  }

  li:hover {
    background: var(--surface-2);
  }

  .wide {
    grid-column: 1 / -1;
    min-width: 0;
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .verify {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  @media (max-width: 900px) {
    .verify {
      flex-direction: column;
      align-items: flex-start;
      gap: 2px;
    }

    /* Little room: show the whole path on more lines instead of cutting off the name. */
    .path {
      max-width: 100%;
      white-space: normal;
      overflow-wrap: anywhere;
    }
  }

  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .strong {
    font-weight: 600;
  }
</style>
