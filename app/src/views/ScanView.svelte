<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import Treemap from "../components/Treemap.svelte";
  import TypeBar from "../components/TypeBar.svelte";
  import * as api from "../lib/api";
  import {
    formatBytes,
    formatCount,
    formatDate,
    formatDuration,
    formatPercent,
    middleEllipsis,
    shortPath,
  } from "../lib/format";
  import { cancelScan, preview, revealLabel, scanState, startScan, ui } from "../lib/app.svelte";

  let { onRemove }: { onRemove?: (path: string) => void } = $props();

  let listing = $state<api.Listing | null>(null);
  let listError = $state("");

  $effect(() => {
    if (scanState.status !== "done") return;
    const id = scanState.currentId;
    void preview.cleans; // reload after a clean
    api
      .listChildren(id)
      .then((l) => {
        if (id === scanState.currentId) listing = l;
      })
      .catch((e) => {
        const message = api.errorMessage(e);
        // The folder on screen was cleaned: go back to the top of the scan.
        if (message === "removed" && scanState.summary) scanState.currentId = scanState.summary.root.id;
        else listError = message;
      });
  });

  // After a clean the backend has already taken the cleaned items out of the scan:
  // refresh the totals shown in the header.
  let seenCleans = preview.cleans;
  $effect(() => {
    if (preview.cleans === seenCleans) return;
    seenCleans = preview.cleans;
    api
      .currentScan()
      .then((summary) => {
        if (summary) scanState.summary = summary;
      })
      .catch(() => {});
  });

  function open(id: number) {
    scanState.currentId = id;
  }

  function goUp() {
    if (parentId !== null) open(parentId);
  }

  /** Backspace or Alt+↑ anywhere in the space map goes up one folder (not while typing). */
  function onWindowKeydown(e: KeyboardEvent) {
    if (scanState.status !== "done" || e.defaultPrevented) return;
    const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, dialog");
    if (typing) return;
    if (e.key === "Backspace" || (e.altKey && e.key === "ArrowUp")) {
      e.preventDefault();
      goUp();
    }
  }

  async function reveal(node: api.NodeView) {
    const path = await api.nodePath(node.id);
    await api.revealPath(path);
  }

  async function remove(node: api.NodeView) {
    const path = await api.nodePath(node.id);
    onRemove?.(path);
  }

  // A scan that has found nothing after a few seconds is usually waiting on a macOS prompt.
  let now = $state(Date.now());
  $effect(() => {
    if (scanState.status !== "scanning") return;
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });
  let startedAt = $state(0);
  $effect(() => {
    if (scanState.status === "scanning") startedAt = Date.now();
  });
  const waitingOnOs = $derived(
    ui.os === "macos" &&
      scanState.status === "scanning" &&
      now - startedAt > 4000 &&
      (scanState.progress?.files ?? 0) === 0,
  );

  const parentId = $derived(
    listing && listing.ancestry.length > 1 ? listing.ancestry[listing.ancestry.length - 2].id : null,
  );
</script>

<svelte:window onkeydown={onWindowKeydown} />

{#if scanState.status === "scanning"}
  <section class="center">
    <div class="card progress">
      <div class="spinner" aria-hidden="true"></div>
      <h2>Scanning</h2>
      <p class="mono path">{scanState.path}</p>
      {#if scanState.progress}
        <dl>
          <div><dt>Files</dt><dd>{formatCount(scanState.progress.files)}</dd></div>
          <div><dt>Folders</dt><dd>{formatCount(scanState.progress.dirs)}</dd></div>
          <div><dt>Size</dt><dd>{formatBytes(scanState.progress.bytes)}</dd></div>
          <div><dt>Time</dt><dd>{formatDuration(scanState.progress.elapsedMs)}</dd></div>
        </dl>
        {#if scanState.progress.current}
          <p class="current mono" title={scanState.progress.current}>
            Reading {middleEllipsis(shortPath(scanState.progress.current, ui.home), 56)}
          </p>
        {/if}
      {/if}
      {#if waitingOnOs}
        <p class="hint">
          <Icon name="lock" size={14} />
          macOS may be asking for permission to read a folder. Click <strong>Allow</strong> in the dialog; if you
          don't, Spacerise skips that folder.
        </p>
      {/if}
      <button class="btn" onclick={cancelScan}>Cancel</button>
    </div>
  </section>
{:else if scanState.status === "error"}
  <section class="center">
    <div class="card progress">
      <Icon name="alert" size={28} />
      <h2>The scan failed</h2>
      <p class="muted">{scanState.error}</p>
      <div class="row">
        <button class="btn" onclick={() => (ui.view = "overview")}>Back</button>
        <button class="btn primary" onclick={() => startScan(scanState.path)}>Try again</button>
      </div>
    </div>
  </section>
{:else if scanState.status === "done" && scanState.summary}
  {@const summary = scanState.summary}
  <section class="results">
    <header>
      <div class="headline">
        <h1>{formatBytes(summary.root.size)}</h1>
        <span class="muted">
          in {formatCount(summary.stats.files)} files · {formatCount(summary.stats.dirs)} folders · scanned in
          {formatDuration(summary.stats.durationMs)}
        </span>
      </div>
      <button class="btn" onclick={() => startScan(summary.rootPath)}>Rescan</button>
    </header>

    {#if summary.permissionDenied > 0 || summary.stats.cloudOnly > 0}
      <div class="notes">
        {#if summary.permissionDenied > 0}
          <span class="note warn"><Icon name="lock" size={14} /> {formatCount(summary.permissionDenied)} items could not be read and are not counted</span>
        {/if}
        {#if summary.stats.cloudOnly > 0}
          <span class="note"><Icon name="cloud" size={14} /> {formatCount(summary.stats.cloudOnly)} cloud-only items (not downloaded)</span>
        {/if}
      </div>
    {/if}

    {#if listing}
      <nav class="crumbs" aria-label="Folder path">
        <button class="btn small ghost" disabled={parentId === null} onclick={goUp} aria-label="Up one folder" title="Up one folder (Backspace)">
          <Icon name="up" size={14} />
        </button>
        {#each listing.ancestry as crumb, i (crumb.id)}
          {#if i > 0}<span class="sep">/</span>{/if}
          <button class="crumb" class:current={crumb.id === listing.node.id} onclick={() => open(crumb.id)}>
            {i === 0 ? crumb.name : crumb.name}
          </button>
        {/each}
      </nav>

      <TypeBar nodeId={scanState.currentId} refresh={preview.cleans} />

      <div class="split">
        <div class="card map">
          {#key preview.cleans}
            <Treemap rootId={scanState.currentId} onOpen={open} onUp={goUp} />
          {/key}
        </div>

        <div class="card list">
          <div class="list-head">
            <span>{formatCount(listing.children.length + listing.omittedCount)} items</span>
            <span>{formatBytes(listing.node.size)}</span>
          </div>
          <ul>
            {#each listing.children as child (child.id)}
              <li>
                <button
                  class="row-main"
                  disabled={child.kind !== "dir" || !child.hasChildren}
                  onclick={() => open(child.id)}
                  title={child.kind === "dir" ? "Open folder" : child.name}
                >
                  <span class="icon"><Icon name={child.kind === "dir" ? "folder" : "file"} size={16} /></span>
                  <span class="name-wrap">
                    <span class="name">{child.name}</span>
                    {#if child.cloudOnly}<span class="badge neutral" title="Stored in the cloud, not on this disk">cloud</span>{/if}
                    {#if child.mountPoint}<span class="badge neutral" title="Another disk mounted here; not scanned">other disk</span>{/if}
                    {#if child.incomplete}<span class="badge review" title="Some items could not be read">partial</span>{/if}
                    {#if child.hardlink}<span class="badge neutral" title="Hard link to a file counted elsewhere">hard link</span>{/if}
                  </span>
                  <span class="meta">
                    <span class="size">{formatBytes(child.size)}</span>
                    <span class="share">
                      <span class="share-fill" style:width={formatPercent(child.size, listing.node.size)}></span>
                    </span>
                    <span class="muted small">
                      {child.kind === "dir" ? `${formatCount(child.files)} files` : formatDate(child.mtime)}
                    </span>
                  </span>
                </button>
                <div class="row-actions">
                  <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {child.name}" onclick={() => reveal(child)}>
                    <Icon name="reveal" size={14} />
                  </button>
                  {#if onRemove}
                    <button class="btn small ghost" title="Remove…" aria-label="Remove {child.name}" onclick={() => remove(child)}>
                      <Icon name="trash" size={14} />
                    </button>
                  {/if}
                </div>
              </li>
            {/each}
            {#if listing.omittedCount > 0}
              <li class="omitted muted">
                … and {formatCount(listing.omittedCount)} smaller items ({formatBytes(listing.omittedSize)})
              </li>
            {/if}
          </ul>
        </div>
      </div>
    {:else if listError}
      <p class="muted">{listError}</p>
    {/if}
  </section>
{:else}
  <section class="center">
    <div class="empty">
      <span class="empty-icon"><Icon name="scan" size={28} /></span>
      <h2>No scan yet</h2>
      <p class="muted">Scan a disk or a folder to see what takes up space, as a map and as a list.</p>
      <button class="btn primary" onclick={() => (ui.view = "overview")}>Choose what to scan</button>
    </div>
  </section>
{/if}

<style>
  .center {
    height: 100%;
    display: grid;
    place-items: center;
    align-content: center;
    gap: 12px;
    padding: 32px;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    max-width: 380px;
    text-align: center;
  }

  .empty p {
    margin: 0;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 16px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .progress {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 28px 36px;
    min-width: 380px;
    max-width: 560px;
    text-align: center;
  }

  .path {
    max-width: 480px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
    margin: 0;
  }

  dl {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 18px;
    margin: 6px 0 4px;
  }

  dt {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  dd {
    margin: 2px 0 0;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .current {
    margin: 0;
    max-width: 480px;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .spinner {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    border: 3px solid var(--accent-soft);
    border-top-color: var(--accent);
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .hint {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    max-width: 420px;
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--review-soft);
    color: var(--text);
    font-size: 13px;
    text-align: left;
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: 10px;
    height: 100%;
    padding: 20px 24px 16px;
    min-height: 0;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .headline {
    display: flex;
    align-items: baseline;
    gap: 12px;
    flex-wrap: wrap;
  }

  .notes {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .note {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: 12px;
    color: var(--text-muted);
  }

  .note.warn {
    background: var(--review-soft);
    color: var(--review);
  }

  .crumbs {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-wrap: wrap;
    font-size: 13px;
  }

  .crumb {
    border: 0;
    background: none;
    padding: 2px 4px;
    border-radius: 5px;
    color: var(--text-muted);
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .crumb:hover {
    background: var(--surface-2);
  }

  .crumb.current {
    color: var(--text);
    font-weight: 600;
  }

  .sep {
    color: var(--text-muted);
  }

  .split {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 5fr) minmax(360px, 3fr);
    gap: 12px;
    min-height: 0;
  }

  @media (max-width: 980px) {
    .results {
      height: auto;
      min-height: 100%;
    }

    .split {
      flex: none;
      grid-template-columns: 1fr;
      grid-template-rows: 300px 360px;
    }
  }

  .map {
    padding: 6px;
    min-height: 0;
  }

  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  .list-head {
    display: flex;
    justify-content: space-between;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
    font-size: 12px;
    color: var(--text-muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 4px;
    overflow-y: auto;
  }

  li {
    position: relative;
    display: flex;
    align-items: center;
    border-radius: 7px;
  }

  li:hover {
    background: var(--surface-2);
  }

  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: 0;
    background: none;
    text-align: left;
  }

  .row-main:disabled {
    cursor: default;
    opacity: 1;
  }

  .icon {
    color: var(--text-muted);
    display: grid;
  }

  .name-wrap {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name-wrap .badge {
    flex-shrink: 0;
  }

  .meta {
    display: grid;
    grid-template-columns: 62px 40px 74px;
    align-items: center;
    gap: 8px;
    font-variant-numeric: tabular-nums;
  }

  .size {
    text-align: right;
    font-weight: 600;
  }

  .share {
    height: 5px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .share-fill {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .small {
    font-size: 11px;
    text-align: right;
  }

  /* Actions float over the row end so they take no width when hidden. */
  .row-actions {
    position: absolute;
    right: 4px;
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 7px;
    background: var(--surface-2);
    opacity: 0;
    pointer-events: none;
  }

  li:hover .row-actions,
  li:focus-within .row-actions {
    opacity: 1;
    pointer-events: auto;
  }

  .omitted {
    padding: 8px 12px;
    font-size: 12px;
  }
</style>
