<script lang="ts">
  import { t, th, tb } from "../lib/i18n.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import Icon from "../components/Icon.svelte";
  import UsageBar from "../components/UsageBar.svelte";
  import FdaBanner from "../components/FdaBanner.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatPercent } from "../lib/format";
  import { scanState, startScan, ui } from "../lib/app.svelte";
  import { cleanState, runAnalysis } from "../lib/clean.svelte";

  let disks = $state<api.DiskInfo[]>([]);
  let folders = $state<api.UserFolders | null>(null);
  let fda = $state<api.AccessStatus>("notApplicable");
  let loading = $state(true);
  let error = $state("");

  $effect(() => {
    Promise.all([api.listDisks(), api.userFolders(), api.fullDiskAccess()])
      .then(([d, f, a]) => {
        disks = d;
        folders = f;
        fda = a;
      })
      .catch((e) => (error = api.errorMessage(e)))
      .finally(() => (loading = false));
  });

  async function chooseFolder() {
    const picked = await open({ directory: true, multiple: false, title: t("Choose a folder to scan") });
    if (typeof picked === "string") startScan(picked);
  }

  /** Opens Smart Clean and analyzes, unless results are already there (or on their way). */
  function freeUpSpace() {
    ui.view = "clean";
    if (cleanState.status === "idle" || cleanState.status === "error") runAnalysis();
  }

  const quick = $derived(
    folders
      ? [
          { label: "Home", path: folders.home },
          { label: "Downloads", path: folders.downloads },
          { label: "Desktop", path: folders.desktop },
        ].filter((f): f is { label: string; path: string } => !!f.path)
      : [],
  );
</script>

<section class="page">
  <header>
    <h1>{t("Overview")}</h1>
  </header>

  <FdaBanner bind:status={fda} />

  {#if error}
    <p class="error">{t("Could not read disks: {error}", { error: tb(error) })}</p>
  {/if}

  <section class="card free" aria-labelledby="free-title">
    <span class="free-icon"><Icon name="sparkles" size={26} /></span>
    <div class="free-text">
      <h2 id="free-title">{t("Free up space")}</h2>
      <p class="muted">{t("Find files you can remove. Nothing is deleted until you confirm.")}</p>
    </div>
    <button class="btn primary big" onclick={freeUpSpace}>
      {cleanState.status === "running" || cleanState.status === "done" ? t("Show results") : t("Analyze")}
    </button>
  </section>

  <div>
    <h2>{t("Disks")}</h2>
    <p class="muted hint">{t("Pick a disk or folder to see what takes up space.")}</p>
  </div>
  {#if loading}
    <p class="muted">{t("Reading disks…")}</p>
  {:else}
    <div class="disks">
      {#each disks as disk (disk.mountPoint)}
        <article class="card disk">
          <div class="top">
            <Icon name="disk" size={22} />
            <div class="title">
              <strong>{disk.label}</strong>
              <span class="muted mono">{disk.mountPoint} · {disk.fileSystem}{disk.removable ? ` · ${t("removable")}` : ""}</span>
            </div>
          </div>
          <UsageBar used={disk.used} total={disk.total} />
          <div class="numbers">
            <span>{@html th("<strong>{used}</strong> used ({percent})", { used: formatBytes(disk.used), percent: formatPercent(disk.used, disk.total) })}</span>
            <span>{@html th("<strong>{free}</strong> free of {total}", { free: formatBytes(disk.available), total: formatBytes(disk.total) })}</span>
          </div>
          <button
            class="btn"
            disabled={scanState.status === "scanning"}
            onclick={() => startScan(disk.scanRoot)}
          >
            <Icon name="scan" size={16} /> {t("Scan disk")}
          </button>
        </article>
      {:else}
        <p class="muted">{t("No disks found.")}</p>
      {/each}
    </div>
  {/if}

  <h2>{t("Folders")}</h2>
  <div class="folders">
    {#each quick as f (f.path)}
      <button class="btn" disabled={scanState.status === "scanning"} onclick={() => startScan(f.path)}>
        <Icon name="folder" size={16} />
        {t(f.label)}
      </button>
    {/each}
    <button class="btn" disabled={scanState.status === "scanning"} onclick={chooseFolder}>
      <Icon name="plus" size={16} /> {t("Choose folder…")}
    </button>
  </div>
  <label class="option">
    <input type="checkbox" bind:checked={scanState.crossFilesystems} />
    {t("Also scan other disks mounted inside the chosen folder")}
  </label>
</section>

<style>
  .page {
    padding: 28px 32px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 980px;
  }

  .hint {
    margin: 2px 0 0;
    font-size: 13px;
  }

  .free {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 18px 20px;
    border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
  }

  .free-icon {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 50px;
    height: 50px;
    border-radius: 14px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .free-text {
    flex: 1;
    min-width: 0;
  }

  .free h2 {
    margin: 0;
    font-size: 18px;
  }

  .free p {
    margin: 2px 0 0;
  }

  .btn.big {
    padding: 10px 22px;
    font-size: 15px;
  }

  h2 {
    margin-top: 10px;
    font-size: 15px;
  }

  .disks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 14px;
  }

  .disk {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
  }

  .disk .btn {
    align-self: flex-start;
  }

  .top {
    display: flex;
    gap: 10px;
    align-items: center;
    color: var(--text-muted);
  }

  .title {
    display: flex;
    flex-direction: column;
    min-width: 0;
    color: var(--text);
  }

  .title span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .numbers {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .numbers :global(strong) {
    color: var(--text);
  }

  .folders {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
    font-size: 13px;
  }

  .error {
    color: var(--danger);
  }
</style>
