<script lang="ts" module>
  import * as api from "../lib/api";

  // Kept while the app is open: coming back shows the last answer at once, then the new one.
  let disks = $state<api.DiskInfo[]>([]);
  let folders = $state<api.UserFolders | null>(null);
  let fda = $state<api.AccessStatus>("notApplicable");
  let loading = $state(true);
  let trends = $state<Record<string, api.DiskPoint[]>>({});
</script>

<script lang="ts">
  import { t, th, tb } from "../lib/i18n.svelte";
  import Icon from "../components/Icon.svelte";
  import UsageBar from "../components/UsageBar.svelte";
  import Sparkline from "../components/Sparkline.svelte";
  import FdaBanner from "../components/FdaBanner.svelte";
  import { formatBytes, formatPercent } from "../lib/format";
  import { scanState, startScan } from "../lib/app.svelte";
  import { cleanState } from "../lib/clean.svelte";
  import { chooseAndScan, freeUpSpace } from "../lib/commands.svelte";
  import { almostFull, recentPoints } from "../lib/disks";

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

  // Free space over time. Read after the disks, because reading them records today's point.
  // It is an extra: if it cannot be read, the page simply does without.
  $effect(() => {
    if (loading) return;
    api
      .diskHistory()
      .then((history) => {
        trends = Object.fromEntries(history.map((h) => [h.mountPoint, recentPoints(h.points)]));
      })
      .catch(() => {});
  });

  /** Smart Clean works on the computer's own disks; a full external disk is only marked. */
  const full = $derived(disks.filter((d) => almostFull(d) && !d.removable));

  const quick = $derived(
    folders
      ? [
          { label: "Home", path: folders.home },
          { label: "Downloads", path: folders.downloads },
          { label: "Desktop", path: folders.desktop },
        ]
          .filter((f): f is { label: string; path: string } => !!f.path)
          // Linux can name the home folder as Downloads or Desktop.
          .filter((f, i, all) => all.findIndex((o) => o.path === f.path) === i)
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

  <section class="card free" class:low={full.length > 0} aria-labelledby="free-title">
    <span class="free-icon"><Icon name="sparkles" size={26} /></span>
    <div class="free-text">
      <h2 id="free-title">{t("Free up space")}</h2>
      {#each full as disk (disk.mountPoint)}
        <p class="low-text">{t("{disk} is almost full: {size} free ({percent}).", { disk: disk.label, size: formatBytes(disk.available), percent: formatPercent(disk.available, disk.total) })}</p>
      {/each}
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
            {#if almostFull(disk)}<span class="badge review">{t("Almost full")}</span>{/if}
          </div>
          <UsageBar used={disk.used} total={disk.total} />
          <div class="numbers">
            <span>{@html th("<strong>{used}</strong> used ({percent})", { used: formatBytes(disk.used), percent: formatPercent(disk.used, disk.total) })}</span>
            <span>{@html th("<strong>{free}</strong> free of {total}", { free: formatBytes(disk.available), total: formatBytes(disk.total) })}</span>
          </div>
          {#if (trends[disk.mountPoint]?.length ?? 0) >= 2}<Sparkline points={trends[disk.mountPoint]} />{/if}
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
    <button class="btn" disabled={scanState.status === "scanning"} onclick={chooseAndScan}>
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

  .free.low {
    border-color: color-mix(in srgb, var(--review) 45%, var(--border));
  }

  .low-text {
    color: var(--review);
    font-weight: 600;
  }

  .top .badge {
    margin-left: auto;
    flex-shrink: 0;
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
    margin-top: auto;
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
