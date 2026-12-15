<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  // Selectable list of files with size, date and "show in file manager".
  import type { SvelteSet } from "svelte/reactivity";
  import Icon from "./Icon.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatDate, shortPath } from "../lib/format";
  import { revealLabel, ui } from "../lib/app.svelte";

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

  const allSelected = $derived(files.length > 0 && files.every((f) => selected.has(f.path)));

  function toggleAll() {
    if (allSelected) files.forEach((f) => selected.delete(f.path));
    else files.forEach((f) => selected.add(f.path));
  }

  function toggle(path: string) {
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
  }
</script>

<div class="card table">
  <div class="head">
    <input type="checkbox" checked={allSelected} onchange={toggleAll} aria-label={t("Select all files")} />
    <span>{t("File")}</span>
    <span class="num">{t("Size")}</span>
    <span class="num">{dateLabel}</span>
    <span></span>
  </div>
  <ul>
    {#each files as file (file.path)}
      <li>
        <input type="checkbox" checked={selected.has(file.path)} onchange={() => toggle(file.path)} aria-label={t("Select {path}", { path: file.path })} />
        <span class="mono path" title={file.path}>{shortPath(file.path, ui.home)}</span>
        <span class="num strong">{formatBytes(file.size)}</span>
        <span class="num muted">{formatDate(dateOf(file))}</span>
        <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {file.path}" onclick={() => api.revealPath(file.path)}>
          <Icon name="reveal" size={14} />
        </button>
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

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .strong {
    font-weight: 600;
  }
</style>
