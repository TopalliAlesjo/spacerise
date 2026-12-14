<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import Icon from "../components/Icon.svelte";
  import UsageBar from "../components/UsageBar.svelte";
  import FdaBanner from "../components/FdaBanner.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatPercent } from "../lib/format";
  import { scanState, startScan } from "../lib/app.svelte";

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
    const picked = await open({ directory: true, multiple: false, title: "Choose a folder to scan" });
    if (typeof picked === "string") startScan(picked);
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
    <h1>Overview</h1>
    <p class="muted">Pick a disk or folder to see what takes up space.</p>
  </header>

  <FdaBanner bind:status={fda} />

  {#if error}
    <p class="error">Could not read disks: {error}</p>
  {/if}

  <h2>Disks</h2>
  {#if loading}
    <p class="muted">Reading disks…</p>
  {:else}
    <div class="disks">
      {#each disks as disk (disk.mountPoint)}
        <article class="card disk">
          <div class="top">
            <Icon name="disk" size={22} />
            <div class="title">
              <strong>{disk.label}</strong>
              <span class="muted mono">{disk.mountPoint} · {disk.fileSystem}{disk.removable ? " · removable" : ""}</span>
            </div>
          </div>
          <UsageBar used={disk.used} total={disk.total} />
          <div class="numbers">
            <span><strong>{formatBytes(disk.used)}</strong> used ({formatPercent(disk.used, disk.total)})</span>
            <span><strong>{formatBytes(disk.available)}</strong> free of {formatBytes(disk.total)}</span>
          </div>
          <button
            class="btn primary"
            disabled={scanState.status === "scanning"}
            onclick={() => startScan(disk.scanRoot)}
          >
            <Icon name="scan" size={16} /> Scan disk
          </button>
        </article>
      {:else}
        <p class="muted">No disks found.</p>
      {/each}
    </div>
  {/if}

  <h2>Folders</h2>
  <div class="folders">
    {#each quick as f (f.path)}
      <button class="btn" disabled={scanState.status === "scanning"} onclick={() => startScan(f.path)}>
        <Icon name="folder" size={16} />
        {f.label}
      </button>
    {/each}
    <button class="btn" disabled={scanState.status === "scanning"} onclick={chooseFolder}>
      <Icon name="plus" size={16} /> Choose folder…
    </button>
  </div>
  <label class="option">
    <input type="checkbox" bind:checked={scanState.crossFilesystems} />
    Also scan other disks mounted inside the chosen folder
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

  header p {
    margin: 4px 0 0;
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

  .numbers strong {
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
