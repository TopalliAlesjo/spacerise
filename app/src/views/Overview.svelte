<script lang="ts" module>
  import * as api from "../lib/api";

  // Kept while the app is open: coming back shows the last answer at once, then the new one.
  let disks = $state<api.DiskInfo[]>([]);
  let folders = $state<api.UserFolders | null>(null);
  let fda = $state<api.AccessStatus>("notApplicable");
  let loading = $state(true);
  let trends = $state<Record<string, api.DiskPoint[]>>({});
  let memory = $state<api.MemoryReport | null>(null);
  let startup = $state<api.StartupItem[] | null>(null);
  let folderSizes = $state<{ scanned: number; children: api.NodeView[] } | null>(null);
</script>

<script lang="ts">
  import { ruleText, t, th, tb, tn } from "../lib/i18n.svelte";
  import Icon from "../components/Icon.svelte";
  import Tile, { type Part } from "../components/Tile.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import UsageBar from "../components/UsageBar.svelte";
  import Sparkline from "../components/Sparkline.svelte";
  import FdaBanner from "../components/FdaBanner.svelte";
  import { baseName, formatAgo, formatBytes, formatCount, formatPercent } from "../lib/format";
  import { openChanges, openStartupPage, preview, reviewItems, scanState, startScan, ui, type View } from "../lib/app.svelte";
  import { appsState } from "../lib/apps.svelte";
  import { cancelCheck, check, CHECK_STEPS, setAutoCheck, startCheck } from "../lib/check.svelte";
  import { changes, changeText, lastWeek, readChanges } from "../lib/changes.svelte";
  import { cleanState, selectedItems } from "../lib/clean.svelte";
  import { chooseAndScan } from "../lib/commands.svelte";
  import { duplicateFinder, duplicateOptions, fileFinders, filesOptions, removableCopies, type FilesTab } from "../lib/finders.svelte";
  import { almostFull, diskName, recentPoints } from "../lib/disks";

  let error = $state("");
  // The box stays in sight right after it was ticked.
  const startedWithAuto = check.auto;

  $effect(() => {
    void preview.cleans; // cleaning and freeing change the disks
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

  // The state of the computer. Extras too: a tile without an answer says so.
  $effect(() => {
    api.memoryStatus().then((m) => (memory = m)).catch(() => {});
  });
  // Listing the startup programs is also when new ones are noticed.
  $effect(() => {
    api
      .startupItems()
      .then((items) => (startup = items))
      .catch(() => {})
      .finally(readChanges);
  });
  $effect(() => {
    if (appsState.apps) readChanges();
  });

  // The biggest folders of the last scan; a clean gives the scan new totals.
  $effect(() => {
    const summary = scanState.summary;
    if (!summary) return;
    api
      .listChildren(summary.root.id, 50)
      .then((l) => (folderSizes = { scanned: summary.root.size, children: l.children.filter((c) => c.kind === "dir").slice(0, 3) }))
      .catch(() => {});
  });

  // ── The big card ───────────────────────────────────────────────────────────
  const chosen = $derived.by(() => {
    void cleanState.selected.size;
    return selectedItems();
  });
  const ready = $derived(chosen.reduce((s, i) => s + i.size, 0));
  const analyzed = $derived(cleanState.status === "done" && cleanState.analysis !== null);

  /** The disk with the user's files: the one mounted closest to the home folder. */
  const mainDisk = $derived.by(() => {
    const own = disks.filter((d) => !d.removable);
    const holding = own.filter((d) => ui.home?.toLowerCase().startsWith(d.mountPoint.toLowerCase()));
    return holding.sort((a, b) => b.mountPoint.length - a.mountPoint.length)[0] ?? own[0] ?? null;
  });

  const notChecked = $derived(check.failed.length > 0 ? t("Could not be checked: {steps}.", { steps: check.failed.map((s) => t(s)).join(", ") }) : "");
  /** The result of the check, as the big card shows it. */
  const checked = $derived(!analyzed ? notChecked : [ready > 0 ? t("{size} ready to free", { size: formatBytes(ready) }) : t("Nothing selected to clean"), notChecked].filter(Boolean).join(". "));

  /** Offered after a check, until the user takes it up; from then on it is in Settings. */
  const autoOffered = $derived(check.last !== null && !startedWithAuto);

  // ── Tiles ──────────────────────────────────────────────────────────────────
  const NOT_YET = "Not checked yet";
  const go = (view: View) => () => (ui.view = view);
  const goFiles = (tab: FilesTab) => () => {
    filesOptions.tab = tab;
    ui.view = "large";
  };
  const part = (label: string, size: number): Part => ({ label, size, text: formatBytes(size) });

  const junk = $derived.by(() => {
    if (!analyzed || !cleanState.analysis) return null;
    const findings = cleanState.analysis.findings.filter((f) => f.size > 0).sort((a, b) => b.size - a.size);
    return { total: cleanState.analysis.total, parts: findings.slice(0, 3).map((f) => part(ruleText(f.rule).name, f.size)) };
  });
  const apps = $derived.by(() => {
    if (!appsState.apps) return null;
    const size = (a: api.AppView) => a.size + a.dataSize;
    const sorted = [...appsState.apps].sort((a, b) => size(b) - size(a));
    return { count: sorted.length, total: sorted.reduce((s, a) => s + size(a), 0), parts: sorted.slice(0, 3).map((a) => part(a.name, size(a))) };
  });
  function filesTile(result: api.FoundFiles | null) {
    if (!result) return null;
    const { files } = result;
    const biggest = [...files].sort((a, b) => b.size - a.size).slice(0, 3);
    return { count: files.length, total: files.reduce((s, f) => s + f.size, 0), parts: biggest.map((f) => part(baseName(f.path), f.size)) };
  }
  const large = $derived(filesTile(fileFinders.large.state.result));
  const shots = $derived(filesTile(fileFinders.screenshots.state.result));
  const copies = $derived.by(() => {
    const groups = duplicateFinder.state.result?.groups;
    if (!groups) return null;
    const sorted = groups.map((g) => ({ g, size: removableCopies(g) })).filter((x) => x.size > 0).sort((a, b) => b.size - a.size);
    return { total: sorted.reduce((s, x) => s + x.size, 0), count: sorted.length, parts: sorted.slice(0, 3).map(({ g, size }) => part(baseName(g.files[0].path), size)) };
  });
  const starting = $derived(startup?.filter((i) => i.enabled) ?? []);
  const avoidable = $derived(starting.filter((i) => i.canChange && i.suggestion?.risk === "safe"));
  const news = $derived(lastWeek(changes.recent?.events ?? []));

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

  <PageStatus running={check.running} start={t("Checking your computer…")} end={checked} />

  <FdaBanner bind:status={fda} />

  {#if error}
    <p class="error" role="alert">{t("Could not read disks: {error}", { error: tb(error) })}</p>
  {/if}

  <section class="card hero" class:low={full.length > 0} aria-labelledby="free-title">
    <div class="lead">
      {#if check.running}
        <h2 id="free-title">{t("Checking your computer…")}</h2>
        <ol class="steps">
          {#each CHECK_STEPS as step, i (step.label)}
            <li class:now={i === check.step} class:later={i > check.step} aria-current={i === check.step ? "step" : undefined}>
              {#if i === check.step}
                <span class="spinner" aria-hidden="true"></span>
              {:else}
                <span class="mark"><Icon name={i > check.step ? "chevron" : check.failed.includes(step.label) ? "alert" : "check"} size={14} /></span>
              {/if}
              {t(step.label)}
            </li>
          {/each}
        </ol>
      {:else if analyzed}
        <p class="eyebrow">{t("Free up space")}</p>
        {#if ready > 0}
          <h2 id="free-title" class="figure">{t("{size} ready to free", { size: formatBytes(ready) })}</h2>
          <p class="muted">{t("Only items marked Safe are selected. You see the whole list before anything is removed.")}</p>
        {:else}
          <h2 id="free-title" class="figure">{t("Nothing selected to clean")}</h2>
          <p class="muted">{t("Have a look at the tiles below: there may be something you no longer need.")}</p>
        {/if}
      {:else}
        <h2 id="free-title" class="figure">{t("Check your computer")}</h2>
        <p class="muted">{t("One click looks at junk, apps, large files, duplicates and old screenshots. Nothing is removed until you confirm.")}</p>
      {/if}
      {#each full as disk (disk.mountPoint)}
        <p class="low-text">{t("{disk} is almost full: {size} free ({percent}).", { disk: diskName(disk), size: formatBytes(disk.available), percent: formatPercent(disk.available, disk.total) })}</p>
      {/each}
      {#if !check.running && notChecked}
        <p class="low-text">{notChecked}</p>
      {/if}
      <div class="actions">
        {#if check.running}
          <button class="btn" onclick={cancelCheck}>{t("Stop")}</button>
        {:else if analyzed}
          {#if ready > 0}
            <button class="btn primary big" disabled={preview.loading} onclick={() => reviewItems(chosen.map((i) => i.id))}>{t("Review & clean…")}</button>
          {/if}
          <button class="btn" onclick={go("clean")}>{t("See everything")}</button>
          <button class="btn ghost" onclick={startCheck}>{t("Check again")}</button>
        {:else}
          <button class="btn primary big" onclick={startCheck}><Icon name="sparkles" size={16} /> {t("Check now")}</button>
        {/if}
        {#if check.last && !check.running}<span class="muted last">{t("Last check: {when}", { when: formatAgo(check.last) })}</span>{/if}
      </div>
      {#if autoOffered && !check.running}
        <label class="auto muted"><input type="checkbox" checked={check.auto} onchange={(e) => setAutoCheck(e.currentTarget.checked)} /> {t("Check by itself when I open Spacerise")}</label>
      {/if}
    </div>
    {#if mainDisk}
      {@const canFree = analyzed ? Math.min(ready, mainDisk.used) : 0}
      <div class="main-disk">
        <span class="muted">{diskName(mainDisk)}</span>
        <span>{@html th("<strong>{free}</strong> free of {total}", { free: formatBytes(mainDisk.available), total: formatBytes(mainDisk.total) })}</span>
        <span class="split" aria-hidden="true">
          <span class="used" style:flex-grow={(mainDisk.used - canFree) / mainDisk.total}></span>
          {#if canFree > 0}<span class="can" style:flex-grow={canFree / mainDisk.total}></span>{/if}
          <span style:flex-grow={mainDisk.available / mainDisk.total}></span>
        </span>
        <span class="legend muted">
          <span><i class="used"></i>{t("Used")}</span>
          {#if canFree > 0}<span><i class="can"></i>{t("Can be freed")}</span>{/if}
          <span><i></i>{t("Free")}</span>
        </span>
      </div>
    {/if}
  </section>

  <h2>{t("Storage")}</h2>
  <div class="tiles">
    <Tile icon="sparkles" title={t("Junk")} busy={cleanState.status === "running"} onclick={go("clean")}
      sub={junk ? t("Smart Clean") : t(NOT_YET)} value={junk ? formatBytes(junk.total) : ""} total={junk?.total} parts={junk?.parts} />
    <Tile icon="scan" title={t("Folders")} busy={scanState.status === "scanning"} onclick={go("scan")}
      sub={folderSizes && scanState.summary ? t("In {folder}", { folder: scanState.summary.rootPath === ui.home ? t("Home folder") : baseName(scanState.summary.rootPath) }) : t(NOT_YET)}
      value={folderSizes ? formatBytes(folderSizes.scanned) : ""} total={folderSizes?.scanned} parts={folderSizes?.children.map((c) => part(c.name, c.size))} />
    <Tile icon="apps" title={t("Applications")} busy={appsState.loading} onclick={go("apps")}
      sub={apps ? t("{size} with their data", { size: formatBytes(apps.total) }) : t(NOT_YET)} value={apps ? formatCount(apps.count) : ""} total={apps?.total} parts={apps?.parts} />
    <Tile icon="file" title={t("Large files")} busy={fileFinders.large.state.running} onclick={goFiles("large")}
      sub={large ? tn(large.count, "{count} file", "{count} files", { count: formatCount(large.count) }) : t(NOT_YET)} value={large ? formatBytes(large.total) : ""} total={large?.total} parts={large?.parts} />
    <Tile icon="copy" title={t("Duplicates")} busy={duplicateFinder.state.running} onclick={go("duplicates")}
      sub={copies ? (copies.count > 0 ? t("In {folder}", { folder: baseName(duplicateOptions.searched) }) : t("No duplicates found")) : t(NOT_YET)} value={copies ? formatBytes(copies.total) : ""} total={copies?.total} parts={copies?.parts} />
    <Tile icon="image" title={t("Screenshots")} busy={fileFinders.screenshots.state.running} onclick={goFiles("screenshots")}
      sub={shots ? tn(shots.count, "{count} file", "{count} files", { count: formatCount(shots.count) }) : t(NOT_YET)} value={shots ? formatBytes(shots.total) : ""} total={shots?.total} parts={shots?.parts} />
  </div>

  <h2>{t("Computer")}</h2>
  <div class="tiles">
    <Tile icon="memory" title={t("Memory")} onclick={go("memory")}
      sub={memory ? t("Used of {total}", { total: formatBytes(memory.status.total) }) : t("Loading…")} value={memory ? formatBytes(memory.status.used) : ""} total={memory?.status.total}
      parts={memory?.apps.slice(0, 3).map((a) => part(a.name, a.memory))} />
    <Tile icon="monitor" title={t("Start by themselves")} onclick={openStartupPage}
      sub={startup ? (avoidable.length > 0 ? tn(avoidable.length, "{count} is safe to turn off", "{count} are safe to turn off", { count: formatCount(avoidable.length) }) : t("Nothing to turn off")) : t("Loading…")}
      value={startup ? formatCount(starting.length) : ""}
      parts={(avoidable.length > 0 ? avoidable : starting).slice(0, 3).map((i) => ({ label: i.name, text: i.running && i.memory > 0 ? formatBytes(i.memory) : "" }))} />
    <Tile icon="trend" title={t("What changed")} onclick={openChanges}
      sub={news.length > 0 ? t("In the last 7 days") : t("Nothing new in the last 7 days")} value={news.length > 0 ? formatCount(news.length) : ""}
      parts={news.slice(0, 3).map((e) => ({ label: e.name, text: changeText(e) }))} />
  </div>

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
              <strong>{diskName(disk)}</strong>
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

  .hero {
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(0, 1fr);
    border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
    background: linear-gradient(115deg, var(--accent-soft), var(--surface) 55%);
  }

  .hero.low {
    border-color: color-mix(in srgb, var(--review) 45%, var(--border));
  }

  .lead {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 168px;
    padding: 20px 22px;
  }

  .lead p {
    margin: 0;
  }

  .eyebrow {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--accent);
  }

  .hero h2 {
    margin: 0;
    font-size: 18px;
  }

  .hero h2.figure {
    font-size: 26px;
    letter-spacing: -0.02em;
    line-height: 1.2;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: auto;
    padding-top: 10px;
  }

  .last {
    margin-left: 4px;
    font-size: 12.5px;
  }

  .steps {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .steps .now {
    font-weight: 600;
  }

  .steps .later {
    color: var(--text-muted);
  }

  .mark {
    display: flex;
    color: var(--safe);
  }

  .later .mark {
    color: var(--border-strong);
  }

  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid var(--surface-3);
    border-top-color: var(--accent);
    border-radius: 50%;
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

  .main-disk {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    padding: 20px 22px;
    border-left: 1px solid var(--border);
  }

  .main-disk :global(strong) {
    font-size: 20px;
    letter-spacing: -0.01em;
  }

  .split {
    display: flex;
    height: 10px;
    margin-top: 8px;
    border-radius: 999px;
    background: var(--surface-3);
    overflow: hidden;
  }

  .split span {
    flex-basis: 0;
  }

  .split .can {
    min-width: 4px;
  }

  .used {
    background: var(--accent);
  }

  .can {
    background: var(--safe);
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    font-size: 12px;
  }

  .legend span {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .legend i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .legend i:not(.used, .can) {
    background: var(--surface-3);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 12px;
  }

  @media (max-width: 860px) {
    .hero {
      grid-template-columns: minmax(0, 1fr);
    }

    .main-disk {
      border-left: 0;
      border-top: 1px solid var(--border);
    }
  }

  .low-text {
    color: var(--review);
    font-weight: 600;
  }

  .top .badge {
    margin-left: auto;
    flex-shrink: 0;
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

  .auto {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
</style>
