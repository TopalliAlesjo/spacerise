<script lang="ts" module>
  export interface VerifyEntry {
    path: string;
    count: number;
    examples: string[];
    size?: number;
  }
</script>

<script lang="ts">
  import { t, tb, tn } from "../lib/i18n.svelte";
  // DLL files, and folders kept because they contain some: where they are, never selectable.
  import { SvelteSet } from "svelte/reactivity";
  import Icon from "./Icon.svelte";
  import LibraryDetails from "./LibraryDetails.svelte";
  import WhoUsesButton from "./WhoUsesButton.svelte";
  import { formatBytes, formatCount, shortPath } from "../lib/format";
  import { openTrash, revealLabel, showInFileManager, ui } from "../lib/app.svelte";
  import { isFullPath, needsVerify } from "../lib/verify";

  let { entries }: { entries: VerifyEntry[] } = $props();

  const uid = $props.id();
  const open = new SvelteSet<number>();

  function toggle(i: number) {
    if (open.has(i)) open.delete(i);
    else open.add(i);
  }

  /** The DLL files to look into: the entry itself, or the examples found in the folder. */
  const filesOf = (entry: VerifyEntry) => (needsVerify(entry.path) && isFullPath(entry.path) ? [entry.path] : entry.examples.filter(isFullPath));

  const nameOf = (path: string) => (isFullPath(path) ? shortPath(path, ui.home) : tb(path));

  function exampleText(entry: VerifyEntry): string {
    const shown = entry.examples.slice(0, 3);
    const names = shown.map((e) => (e.startsWith(entry.path) ? e.slice(entry.path.length).replace(/^[\\/]+/, "") : shortPath(e, ui.home)));
    const more = entry.count - shown.length;
    return names.join(", ") + (more > 0 ? " " + tn(more, "and {count} more", "and {count} more files", { count: formatCount(more) }) : "");
  }
</script>

<p class="muted small">
  {t("Programs may need these files. Spacerise never removes them. Check where they are and which program uses them.")}
</p>
<ul>
  {#each entries as entry, i (i)}
    <li>
      <div class="row">
        <span class="mono path" title={entry.path}>{nameOf(entry.path)}</span>
        {#if entry.size !== undefined}<span class="muted size">{formatBytes(entry.size)}</span>{/if}
        {#if filesOf(entry).length > 0}
          <WhoUsesButton path={entry.path} open={open.has(i)} controls="{uid}-{i}" onToggle={() => toggle(i)} />
        {/if}
        {#if isFullPath(entry.path)}
          <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {entry.path}" onclick={() => showInFileManager(entry.path)}>
            <Icon name="reveal" size={14} />
          </button>
        {:else}
          <button class="btn small ghost" title={t("Open Trash")} aria-label={t("Open Trash")} onclick={openTrash}>
            <Icon name="trash" size={14} />
          </button>
        {/if}
      </div>
      {#if !needsVerify(entry.path)}
        <span class="muted small">
          {tn(entry.count, "Contains {count} DLL file: folder kept", "Contains {count} DLL files: folder kept", { count: formatCount(entry.count) })}
        </span>
        {#if entry.examples.length > 0}<span class="muted mono examples">{exampleText(entry)}</span>{/if}
      {/if}
      {#if open.has(i)}<LibraryDetails paths={filesOf(entry)} id="{uid}-{i}" />{/if}
    </li>
  {/each}
</ul>

<style>
  p {
    margin: 0;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: min(420px, 60vh);
    overflow-y: auto;
  }

  li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 8px;
    border-radius: 6px;
  }

  li:hover {
    background: var(--surface-2);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .size {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .small {
    font-size: 12px;
  }

  .examples {
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
