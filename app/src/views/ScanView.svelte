<script lang="ts">
  import { t, th, tn, tb } from "../lib/i18n.svelte";
  import Icon from "../components/Icon.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import Treemap from "../components/Treemap.svelte";
  import TypeBar from "../components/TypeBar.svelte";
  import * as api from "../lib/api";
  import {
    formatAgo,
    formatBytes,
    formatCount,
    formatDate,
    formatDuration,
    baseName,
    formatSignedBytes,
    middleEllipsis,
    shortPath,
  } from "../lib/format";
  import { cancelScan, notice, preview, revealLabel, scanState, showInFileManager, startScan, ui, exportFolder, exporting } from "../lib/app.svelte";
  import { needsVerify } from "../lib/verify";
  import { SvelteSet } from "svelte/reactivity";
  import VerifyBadge from "../components/VerifyBadge.svelte";
  import LibraryDetails from "../components/LibraryDetails.svelte";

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

  function open(id: number) {
    scanState.currentId = id;
  }

  // ── Find by name ───────────────────────────────────────────────────────────
  let query = $state("");
  let search = $state<api.SearchResults | null>(null);
  let searchError = $state("");
  let searchInput = $state<HTMLInputElement>();
  const searching = $derived(query.trim().length > 0);

  $effect(() => {
    const q = query.trim();
    void preview.cleans; // cleaned items disappear from the results
    if (!q || scanState.status !== "done") {
      search = null;
      searchError = "";
      return;
    }
    const timer = setTimeout(() => {
      api
        .searchScan(q, 200)
        .then((r) => {
          if (q === query.trim()) {
            search = r;
            searchError = "";
          }
        })
        .catch((e) => (searchError = api.errorMessage(e)));
    }, 180);
    return () => clearTimeout(timer);
  });

  /** Opens a match: a folder is shown itself, a file inside its folder. */
  function openMatch(hit: api.SearchResult) {
    const target = hit.kind === "dir" && hit.hasChildren ? hit.id : hit.parent;
    if (target !== null) open(target);
    query = "";
  }

  /** Path of a match's folder, relative to the scanned folder. */
  function matchFolder(hit: api.SearchResult): string {
    const root = scanState.summary?.rootPath ?? "";
    const folder = hit.path.slice(0, Math.max(0, hit.path.length - hit.name.length - 1));
    const rel = folder.startsWith(root) ? folder.slice(root.length).replace(/^[\\/]/, "") : folder;
    return rel || t("(top level)");
  }

  // ── What changed since the previous scan ────────────────────────────────────
  let showChanges = $state(false);
  let changeError = $state("");

  async function openChange(change: api.FolderChange) {
    changeError = "";
    try {
      const id = await api.findNode(change.path);
      if (id === null) {
        changeError = t("That folder is no longer in this scan.");
        return;
      }
      showChanges = false;
      open(id);
    } catch (e) {
      changeError = tb(api.errorMessage(e));
    }
  }

  /** A share as a CSS width (always with a dot, whatever the interface language). */
  function cssPercent(part: number, total: number): string {
    return `${total > 0 ? Math.min(100, (part / total) * 100) : 0}%`;
  }

  /** A folder size from a snapshot; 0 only means it was too small to be recorded. */
  function sizeOrUnder(size: number, threshold: number): string {
    return size === 0 ? t("under {size}", { size: formatBytes(threshold) }) : formatBytes(size);
  }

  function relative(path: string): string {
    const root = scanState.summary?.rootPath ?? "";
    const rel = path.startsWith(root) ? path.slice(root.length).replace(/^[\\/]/, "") : path;
    return rel || path;
  }

  function goUp() {
    if (parentId !== null) open(parentId);
  }

  /** Backspace or Alt+↑ anywhere in the space map goes up one folder (not while typing).
   *  Cmd/Ctrl+F finds by name. */
  function onWindowKeydown(e: KeyboardEvent) {
    if (scanState.status !== "done" || e.defaultPrevented) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
      e.preventDefault();
      searchInput?.focus();
      searchInput?.select();
      return;
    }
    const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, dialog");
    if (typing) return;
    if (e.key === "Backspace" || (e.altKey && e.key === "ArrowUp")) {
      e.preventDefault();
      goUp();
    }
  }

  const reveal = (node: api.NodeView) => showInFileManager(api.nodePath(node.id));

  /** DLL files are shown but never offered for removal. A link to one is only a link. */
  const toVerify = (node: api.NodeView) => node.kind === "file" && needsVerify(node.name);

  /** DLL files whose details are open in the list. */
  const detailed = new SvelteSet<number>();
  const detailPaths = $state<Record<number, string>>({});

  async function toggleDetails(node: api.NodeView) {
    if (detailed.has(node.id)) {
      detailed.delete(node.id);
      return;
    }
    try {
      detailPaths[node.id] = await api.nodePath(node.id);
      detailed.add(node.id);
    } catch (e) {
      notice.error = api.errorMessage(e);
    }
  }

  // Ids belong to one scan: another scan starts with nothing open and no old export note.
  $effect(() => {
    if (scanState.status !== "scanning") return;
    detailed.clear();
    exporting.done = null;
    exporting.error = "";
  });

  async function remove(node: api.NodeView) {
    try {
      onRemove?.(await api.nodePath(node.id));
    } catch (e) {
      notice.error = api.errorMessage(e);
    }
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

{#snippet whoUses(node: api.NodeView)}
  <button
    class="btn small ghost"
    title={t("Who uses it?")}
    aria-label="{t('Who uses it?')} {node.name}"
    aria-expanded={detailed.has(node.id)}
    aria-controls={detailed.has(node.id) ? `dll-${node.id}` : undefined}
    onclick={() => toggleDetails(node)}
  >
    <Icon name="question" size={14} />
  </button>
{/snippet}

{#snippet dllDetails(node: api.NodeView)}
  {#if detailed.has(node.id)}
    <li class="dll-details"><LibraryDetails paths={[detailPaths[node.id]]} id="dll-{node.id}" /></li>
  {/if}
{/snippet}

<PageStatus
  running={scanState.status === "scanning"}
  start={t("Scanning")}
  end={scanState.status === "done" && scanState.summary
    ? `${formatBytes(scanState.summary.root.size)} ${tn(scanState.summary.stats.files, "in {count} file", "in {count} files", { count: formatCount(scanState.summary.stats.files) })}`
    : ""}
/>

{#if scanState.status === "scanning"}
  <section class="center">
    <div class="card progress">
      <div class="spinner" aria-hidden="true"></div>
      <h2>{t("Scanning")}</h2>
      <p class="mono path">{scanState.path}</p>
      {#if scanState.progress}
        <dl>
          <div><dt>{t("Files")}</dt><dd>{formatCount(scanState.progress.files)}</dd></div>
          <div><dt>{t("Folders")}</dt><dd>{formatCount(scanState.progress.dirs)}</dd></div>
          <div><dt>{t("Size")}</dt><dd>{formatBytes(scanState.progress.bytes)}</dd></div>
          <div><dt>{t("Time")}</dt><dd>{formatDuration(scanState.progress.elapsedMs)}</dd></div>
        </dl>
        {#if scanState.progress.current}
          <p class="current mono" title={scanState.progress.current}>
            {t("Reading {path}", { path: middleEllipsis(shortPath(scanState.progress.current, ui.home), 56) })}
          </p>
        {/if}
      {/if}
      {#if waitingOnOs}
        <p class="hint">
          <Icon name="lock" size={14} />
          <span>{@html th("macOS may be asking for permission to read a folder. Click <strong>Allow</strong> in the dialog; if you don't, Spacerise skips that folder.")}</span>
        </p>
      {/if}
      <button class="btn" onclick={cancelScan}>{t("Cancel")}</button>
    </div>
  </section>
{:else if scanState.status === "error"}
  <section class="center">
    <div class="card progress">
      <Icon name="alert" size={28} />
      <h2>{t("The scan failed")}</h2>
      <p class="muted" role="alert">{tb(scanState.error)}</p>
      <div class="row">
        <button class="btn" onclick={() => (ui.view = "overview")}>{t("Back")}</button>
        <button class="btn primary" onclick={() => startScan(scanState.path)}>{t("Try again")}</button>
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
          {tn(summary.stats.files, "in {count} file", "in {count} files", { count: formatCount(summary.stats.files) })} ·
          {tn(summary.stats.dirs, "{count} folder", "{count} folders", { count: formatCount(summary.stats.dirs) })} ·
          {t("scanned in {time}", { time: formatDuration(summary.stats.durationMs) })}
        </span>
      </div>
      <div class="header-actions">
        {#if summary.changes}
          {@const delta = summary.changes.after - summary.changes.before}
          <button
            class="btn small changes-toggle"
            class:open={showChanges}
            aria-expanded={showChanges}
            aria-controls="changes-panel"
            onclick={() => (showChanges = !showChanges)}
          >
            <Icon name="trend" size={14} />
            {t(Math.abs(delta) < 1e6 ? "No real change since the previous scan ({when})" : "{delta} since the previous scan ({when})", { delta: formatSignedBytes(delta), when: formatAgo(summary.changes.since) })}
          </button>
        {/if}
        {#if listing}
          {@const shown = listing.node}
          <button
            class="btn small"
            aria-disabled={exporting.running}
            title={t("Save the content of {name} as a table", { name: shown.name })}
            onclick={() => exportFolder(shown.id, shown.name)}
          >
            <Icon name="export" size={14} />
            {exporting.running ? t("Exporting…") : t("Export CSV…")}
          </button>
        {/if}
        <button class="btn" onclick={() => startScan(summary.rootPath)}>{t("Rescan")}</button>
      </div>
    </header>

    {#if exporting.done}
      {@const saved = exporting.done}
      <p class="export-note" role="status">
        <Icon name="check" size={14} />
        <span class="export-text">{tn(saved.rows, "{count} row saved in {name}", "{count} rows saved in {name}", { count: formatCount(saved.rows), name: baseName(saved.path) })}</span>
        <button class="btn small ghost" onclick={() => showInFileManager(saved.path)}>{revealLabel()}</button>
        <button class="btn small ghost" aria-label={t("Dismiss")} onclick={() => (exporting.done = null)}><Icon name="x" size={14} /></button>
      </p>
    {:else if exporting.error}
      <p class="export-note failed" role="alert">
        <Icon name="alert" size={14} />
        <span class="export-text">{t("Could not export: {error}", { error: tb(exporting.error) })}</span>
        <button class="btn small ghost" aria-label={t("Dismiss")} onclick={() => (exporting.error = "")}><Icon name="x" size={14} /></button>
      </p>
    {/if}

    {#if showChanges && summary.changes}
      {@const changes = summary.changes}
      <div class="card changes" id="changes-panel" role="region" aria-label={t("What changed since the previous scan")}>
        <div class="changes-head">
          <div>
            <strong>{t("What changed since {date}", { date: formatDate(changes.since) })}</strong>
            <span class="muted small-text">{formatBytes(changes.before)} → {formatBytes(changes.after)}</span>
          </div>
          <button class="btn small ghost" aria-label={t("Close")} onclick={() => (showChanges = false)}>
            <Icon name="x" size={14} />
          </button>
        </div>
        {#if changes.grew.length === 0 && changes.shrank.length === 0}
          <p class="muted small-text">{t("No folder grew or shrank by much.")}</p>
        {:else}
          <div class="changes-cols">
            {#each [{ title: "Grew", list: changes.grew, cls: "up" }, { title: "Shrank", list: changes.shrank, cls: "down" }] as col (col.title)}
              {#if col.list.length > 0}
                <div>
                  <h3>{t(col.title)}</h3>
                  <ul class="change-list">
                    {#each col.list as change (change.path)}
                      <li>
                        <button class="change" onclick={() => openChange(change)} title={change.path}>
                          <span class="delta {col.cls}">{formatSignedBytes(change.after - change.before)}</span>
                          <span class="name">{middleEllipsis(relative(change.path), 60)}</span>
                          <span class="muted small-text">
                            {sizeOrUnder(change.before, changes.threshold)} → {sizeOrUnder(change.after, changes.threshold)}
                          </span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                </div>
              {/if}
            {/each}
          </div>
        {/if}
        {#if Math.abs(changes.unreadableAfter - changes.unreadableBefore) > Math.max(20, changes.unreadableBefore / 5)}
          <p class="muted small-text">
            <Icon name="lock" size={12} />
            {t("Items that could not be read: {before} in the earlier scan, {after} in this one. Part of the difference is only what each scan could see.", { before: formatCount(changes.unreadableBefore), after: formatCount(changes.unreadableAfter) })}
          </p>
        {/if}
        {#if changeError}<p class="muted small-text" role="alert">{changeError}</p>{/if}
      </div>
    {/if}

    {#if summary.permissionDenied > 0 || summary.stats.cloudOnly > 0 || scanState.outdated}
      <div class="notes">
        {#if scanState.outdated}
          <span class="note"><Icon name="undo" size={14} /> {t("Items you put back are not shown here until you scan again")}</span>
        {/if}
        {#if summary.permissionDenied > 0}
          <span class="note warn"><Icon name="lock" size={14} /> {tn(summary.permissionDenied, "{count} item could not be read and is not counted", "{count} items could not be read and are not counted", { count: formatCount(summary.permissionDenied) })}</span>
        {/if}
        {#if summary.stats.cloudOnly > 0}
          <span class="note"><Icon name="cloud" size={14} /> {tn(summary.stats.cloudOnly, "{count} cloud-only item (not downloaded)", "{count} cloud-only items (not downloaded)", { count: formatCount(summary.stats.cloudOnly) })}</span>
        {/if}
      </div>
    {/if}

    {#if listing}
      <nav class="crumbs" aria-label={t("Folder path")}>
        <button class="btn small ghost" disabled={parentId === null} onclick={goUp} aria-label={t("Up one folder")} title={t("Up one folder (Backspace)")}>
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
          <div class="search">
            <Icon name="search" size={14} />
            <input
              type="search"
              placeholder={t("Find by name, e.g. invoice or *.mp4")}
              aria-label={t("Find files and folders by name")}
              bind:value={query}
              bind:this={searchInput}
              onkeydown={(e) => {
                if (e.key === "Escape") query = "";
              }}
            />
          </div>
          <div class="list-head">
            {#if searching}
              <span aria-live="polite">
                {#if search}
                  {tn(search.total, "{count} match", "{count} matches", { count: formatCount(search.total) })}{search.total > search.results.length ? t(", {count} largest shown", { count: formatCount(search.results.length) }) : ""}
                {:else}
                  {t("Searching…")}
                {/if}
              </span>
              <button class="link" onclick={() => (query = "")}>{t("Clear")}</button>
            {:else}
              <span>{tn(listing.children.length + listing.omittedCount, "{count} item", "{count} items", { count: formatCount(listing.children.length + listing.omittedCount) })}</span>
              <span>{formatBytes(listing.node.size)}</span>
            {/if}
          </div>
          {#if searching}
            <ul aria-label={t("Search results")}>
              {#if searchError}
                <li class="omitted muted"><span role="alert">{tb(searchError)}</span></li>
              {:else if search && search.total === 0}
                <li class="omitted muted">{t("Nothing in this scan is named like “{query}”.", { query: query.trim() })}</li>
              {/if}
              {#each search?.results ?? [] as hit (hit.id)}
                <li>
                  <button class="row-main" onclick={() => openMatch(hit)} title={hit.path}>
                    <span class="icon"><Icon name={hit.kind === "dir" ? "folder" : "file"} size={16} /></span>
                    <span class="name-wrap stacked">
                      <span class="name">{hit.name}</span>
                      <span class="where muted">{middleEllipsis(matchFolder(hit), 48)}</span>
                    </span>
                    {#if toVerify(hit)}<VerifyBadge compact />{/if}
                    <span class="meta">
                      <span class="size">{formatBytes(hit.size)}</span>
                      <span class="share">
                        <span class="share-fill" style:width={cssPercent(hit.size, summary.root.size)}></span>
                      </span>
                      <span class="muted small">
                        {hit.kind === "dir" ? tn(hit.files, "{count} file", "{count} files", { count: formatCount(hit.files) }) : formatDate(hit.mtime)}
                      </span>
                    </span>
                  </button>
                  <div class="row-actions">
                    {#if toVerify(hit)}{@render whoUses(hit)}{/if}
                    <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {hit.name}" onclick={() => showInFileManager(hit.path)}>
                      <Icon name="reveal" size={14} />
                    </button>
                    {#if onRemove && !toVerify(hit)}
                      <button class="btn small ghost" title={t("Remove…")} aria-label={t("Remove {name}", { name: hit.name })} disabled={preview.loading} onclick={() => onRemove?.(hit.path)}>
                        <Icon name="trash" size={14} />
                      </button>
                    {/if}
                  </div>
                </li>
                {@render dllDetails(hit)}
              {/each}
            </ul>
          {:else}
          <ul>
            {#each listing.children as child (child.id)}
              <li>
                <button
                  class="row-main"
                  disabled={child.kind !== "dir" || !child.hasChildren}
                  onclick={() => open(child.id)}
                  title={child.kind === "dir" ? t("Open folder") : child.name}
                >
                  <span class="icon"><Icon name={child.kind === "dir" ? "folder" : "file"} size={16} /></span>
                  <span class="name-wrap">
                    <span class="name">{child.name}</span>
                    {#if toVerify(child)}<VerifyBadge compact />{/if}
                    {#if child.cloudOnly}<span class="badge neutral" title={t("Stored in the cloud, not on this disk")}>{t("cloud")}</span>{/if}
                    {#if child.mountPoint}<span class="badge neutral" title={t("Another disk mounted here; not scanned")}>{t("other disk")}</span>{/if}
                    {#if child.incomplete}<span class="badge review" title={t("Some items could not be read")}>{t("partial")}</span>{/if}
                    {#if child.hardlink}<span class="badge neutral" title={t("Hard link to a file counted elsewhere")}>{t("hard link")}</span>{/if}
                  </span>
                  <span class="meta">
                    <span class="size">{formatBytes(child.size)}</span>
                    <span class="share">
                      <span class="share-fill" style:width={cssPercent(child.size, listing.node.size)}></span>
                    </span>
                    <span class="muted small">
                      {child.kind === "dir" ? tn(child.files, "{count} file", "{count} files", { count: formatCount(child.files) }) : formatDate(child.mtime)}
                    </span>
                  </span>
                </button>
                <div class="row-actions">
                  {#if toVerify(child)}{@render whoUses(child)}{/if}
                  <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {child.name}" onclick={() => reveal(child)}>
                    <Icon name="reveal" size={14} />
                  </button>
                  {#if onRemove && !toVerify(child)}
                    <button class="btn small ghost" title={t("Remove…")} aria-label={t("Remove {name}", { name: child.name })} disabled={preview.loading} onclick={() => remove(child)}>
                      <Icon name="trash" size={14} />
                    </button>
                  {/if}
                </div>
              </li>
              {@render dllDetails(child)}
            {/each}
            {#if listing.omittedCount > 0}
              <li class="omitted muted">
                … {tn(listing.omittedCount, "and {count} smaller item ({size})", "and {count} smaller items ({size})", { count: formatCount(listing.omittedCount), size: formatBytes(listing.omittedSize) })}
              </li>
            {/if}
          </ul>
          {/if}
        </div>
      </div>
    {:else if listError}
      <p class="muted" role="alert">{tb(listError)}</p>
    {/if}
  </section>
{:else}
  <section class="center">
    <div class="empty">
      <span class="empty-icon"><Icon name="scan" size={28} /></span>
      <h2>{t("No scan yet")}</h2>
      <p class="muted">{t("Scan a disk or a folder to see what takes up space, as a map and as a list.")}</p>
      <button class="btn primary" onclick={() => (ui.view = "overview")}>{t("Choose what to scan")}</button>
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
    flex-wrap: wrap;
    gap: 8px;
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
    container-type: inline-size;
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
    overflow: hidden auto;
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
    min-width: 96px;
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

  /* In a narrow list the name comes first: size and date go one above the other. */
  @container (max-width: 520px) {
    .meta {
      grid-template-columns: 74px;
      gap: 0;
    }

    .share {
      display: none;
    }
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

  .dll-details > :global(.details) {
    flex: 1;
    min-width: 0;
  }

  .dll-details:hover {
    background: none;
  }

  .export-note {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 13px;
    color: var(--safe);
  }

  .export-note.failed {
    color: var(--danger);
  }

  .export-text {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .omitted {
    padding: 8px 12px;
    font-size: 12px;
  }

  .header-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .changes-toggle.open {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .changes {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 40%;
    overflow-y: auto;
  }

  .changes-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .changes-head > div {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }

  .small-text {
    font-size: 12px;
    margin: 0;
  }

  .changes-cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 12px;
  }

  .changes h3 {
    margin: 0 0 4px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  .change-list {
    padding: 0;
    overflow: visible;
  }

  .change {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 84px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 5px 8px;
    border: 0;
    border-radius: 7px;
    background: none;
    text-align: left;
    font-size: 13px;
  }

  .change:disabled {
    cursor: default;
    opacity: 1;
  }

  .change .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .delta {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .delta.up {
    color: var(--review);
  }

  .delta.down {
    color: var(--safe);
  }

  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 10px 0;
    color: var(--text-muted);
  }

  .search input {
    flex: 1;
    min-width: 0;
    padding: 5px 9px;
  }

  .link {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent);
    font-size: 12px;
  }

  .link:hover {
    text-decoration: underline;
  }

  .stacked {
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    overflow: hidden;
  }

  .where {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
  }
</style>
