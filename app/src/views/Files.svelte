<script lang="ts">
  import { t, th, tn, tb } from "../lib/i18n.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import EmptyFolders from "../components/EmptyFolders.svelte";
  import FileTable from "../components/FileTable.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import * as api from "../lib/api";
  import { formatAgo, formatBytes, folderName, formatCount } from "../lib/format";
  import { cancelScan, preview, reviewPaths, scanState, ui } from "../lib/app.svelte";
  import { emptyFinder, fileFinders, filesOptions as options, findFiles, rescan, scanAgain } from "../lib/finders.svelte";

  const tab = $derived(options.tab);
  const finder = $derived(fileFinders[tab === "empty" ? "large" : tab]);
  const selected = $derived(finder.selected);
  const { result, error } = $derived(finder.state);
  const rescanning = $derived(tab === "large" && rescan.running);
  const running = $derived(finder.state.running || rescanning);
  const progress = $derived(rescanning ? scanState.progress : finder.state.progress);

  const found = $derived(
    result ? tn(result.files.length, "{count} file in {folders}", "{count} files in {folders}", { count: formatCount(result.files.length), folders: result.roots.map((r) => folderName(r, ui.home)).join(", ") }) : "",
  );
  const foundEmpty = $derived.by(() => {
    const r = emptyFinder.state.result;
    return r ? tn(r.folders.length, "{count} empty folder in {folder}", "{count} empty folders in {folder}", { count: formatCount(r.folders.length), folder: folderName(r.root, ui.home) }) : "";
  });

  const selectedSize = $derived(result ? result.files.filter((f) => selected.has(f.path)).reduce((s, f) => s + f.size, 0) : 0);
</script>

<section class="page">
  <header>
    <h1>{t("Large & old files")}</h1>
    <p class="muted">{t("Nothing here is selected for you: these may be files you still want. Review each one.")}</p>
  </header>

  <div class="tabs" role="group" aria-label={t("Large & old files")}>
    <button aria-pressed={tab === "large"} class:active={tab === "large"} onclick={() => (options.tab = "large")}>{t("Large files")}</button>
    <button aria-pressed={tab === "old"} class:active={tab === "old"} onclick={() => (options.tab = "old")}>{t("Old files")}</button>
    <button aria-pressed={tab === "screenshots"} class:active={tab === "screenshots"} onclick={() => (options.tab = "screenshots")}>{t("Screenshots")}</button>
    <button aria-pressed={tab === "empty"} class:active={tab === "empty"} onclick={() => (options.tab = "empty")}>{t("Empty folders")}</button>
  </div>

  {#key tab}
    <PageStatus running={tab === "empty" ? emptyFinder.state.running : running} start={t("Searching…")} end={tab === "empty" ? foundEmpty : found} />
  {/key}

  {#if tab === "empty"}
    <EmptyFolders />
  {:else}
    <div class="controls">
      {#if tab === "large"}
        <label>
          {t("At least")}
          <select bind:value={options.minLarge}>
            <option value={100e6}>100 MB</option>
            <option value={500e6}>500 MB</option>
            <option value={1e9}>1 GB</option>
            <option value={5e9}>5 GB</option>
          </select>
        </label>
        <label>
          {t("Type")}
          <select bind:value={options.onlyType}>
            <option value={null}>{t("All files")}</option>
            {#each api.FILE_TYPES as ft (ft.id)}<option value={ft.id}>{t(ft.label)}</option>{/each}
          </select>
        </label>
      {:else if tab === "screenshots"}
        <label>
          {t("Older than")}
          <select bind:value={options.shotDays}>
            <option value={30}>{t("1 month")}</option>
            <option value={90}>{t("3 months")}</option>
            <option value={180}>{t("6 months")}</option>
            <option value={365}>{t("1 year")}</option>
          </select>
        </label>
        <span class="muted small">{t("On the Desktop, in Pictures and in Downloads, by name.")}</span>
      {:else}
        <label>
          {t("Not used for")}
          <select bind:value={options.months}>
            <option value={3}>{t("3 months")}</option>
            <option value={6}>{t("6 months")}</option>
            <option value={12}>{t("1 year")}</option>
            <option value={24}>{t("2 years")}</option>
          </select>
        </label>
        <span class="muted small">{t("In Downloads and Desktop. “Last used” is approximate on some systems.")}</span>
      {/if}
      <!-- One button for both, so that the keyboard stays on it. -->
      <button class="btn" class:primary={!running} onclick={() => (rescanning ? cancelScan() : running ? finder.cancel() : findFiles(tab))}>{running ? t("Cancel") : t("Find")}</button>
      {#if tab === "large"}
        {#if scanState.summary}
          {@const folder = folderName(scanState.summary.rootPath, ui.home)}
          <span class="muted small">{scanState.scannedAt ? t("Last scan: {folder}, {when}", { folder, when: formatAgo(scanState.scannedAt) }) : t("Last scan: {folder}", { folder })}</span>
          <button class="btn small" aria-disabled={running} onclick={() => running || scanAgain()}>{t("Scan again")}</button>
        {:else}
          <span class="muted small">{t("Scans your home folder first.")}</span>
        {/if}
      {/if}
    </div>

    {#if running}
      <p class="muted">
        {t("Searching…")}
        {#if progress}{tn(progress.files, "{count} file scanned", "{count} files scanned", { count: formatCount(progress.files) })}{/if}
      </p>
    {/if}
    {#if error}<p class="error" role="alert">{tb(error)}</p>{/if}

    {#if result}
      <p class="muted small">
        {found}
      </p>
      {#if result.files.length > 0}
        <FileTable
          files={result.files}
          {selected}
          dateOf={(f) => (tab === "old" ? f.lastUsed : f.mtime)}
          dateLabel={tab === "old" ? t("Last used") : tab === "screenshots" ? t("Taken") : t("Modified")}
        />
        <div class="bar card">
          <span>{@html th(selected.size === 1 ? "<strong>{count}</strong> file selected · <strong>{size}</strong>" : "<strong>{count}</strong> files selected · <strong>{size}</strong>", { count: formatCount(selected.size), size: formatBytes(selectedSize) })}</span>
          <button class="btn primary" disabled={selected.size === 0 || preview.loading} onclick={() => reviewPaths([...selected], tab)}>{t("Review & remove…")}</button>
        </div>
      {:else if tab === "large"}
        <EmptyState icon="check" heading={t("No files this large")} body={t("Try a smaller size or another type.")} />
      {:else if tab === "screenshots"}
        <EmptyState icon="check" heading={t("No old screenshots")} body={t("There are none older than that. Try a shorter time.")} />
      {:else}
        <EmptyState icon="check" heading={t("No old files")} body={t("Everything in Downloads and Desktop was used more recently than that. Try a shorter time.")} />
      {/if}
    {:else if !running && !error}
      {#if tab === "large"}
        <EmptyState icon="file" heading={t("Find the files that take the most space")} body={t("Choose a size and a type, then press Find. You decide what to remove from the list.")} />
      {:else if tab === "screenshots"}
        <EmptyState icon="image" heading={t("Find screenshots you no longer need")} body={t("They pile up on the Desktop. Choose how old they must be, then press Find. You decide what to remove from the list.")} />
      {:else}
        <EmptyState icon="history" heading={t("Find files you no longer use")} body={t("Choose how long a file must have been unused, then press Find. You decide what to remove from the list.")} />
      {/if}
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
