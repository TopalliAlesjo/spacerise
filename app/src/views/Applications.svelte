<script lang="ts" module>
  import { SvelteSet } from "svelte/reactivity";
  import type { AppView } from "../lib/api";

  type Sort = "size" | "name" | "used";
  type Show = "all" | "removable" | "unused";

  // Kept while the app is open, so the list looks the same when the user comes back.
  let query = $state("");
  let sort = $state<Sort>("size");
  let show = $state<Show>("all");
  const open = new SvelteSet<string>();
  /** The app whose uninstaller is running, or whose system page is open: its row says so. */
  let opened = $state<{ app: AppView; page: boolean } | null>(null);
  /** The app that was just uninstalled, and what it left behind. */
  let removed = $state<{ id: string; name: string; left: { count: number; size: number } | null; cleans: number } | null>(null);
</script>

<script lang="ts">
  // Installed apps with their size and the data they keep, and one way to remove each.
  import { untrack } from "svelte";
  import { t, tb, tn } from "../lib/i18n.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import Icon from "../components/Icon.svelte";
  import * as api from "../lib/api";
  import { appGone, appsState, cancelApps, canAskToQuit, loadApps, quitAndWait } from "../lib/apps.svelte";
  import { tasks } from "../lib/tasks.svelte";
  import { formatBytes, formatCount, formatDate, shortPath } from "../lib/format";
  import { check as fullCheck } from "../lib/check.svelte";
  import { notice, openStartupPage, preview, revealLabel, reviewLeftBehind, reviewUninstall, showInFileManager, ui } from "../lib/app.svelte";

  const uid = $props.id();

  // The engine runs one long task at a time: opening this page must not stop a scan, nor come
  // between two steps of the check, which lists the applications itself.
  const busy = $derived(fullCheck.running || (tasks.running !== null && tasks.running !== "apps") || tasks.changing !== null);

  $effect(() => {
    appsState.paused = false;
  });
  // Nor may it stop a clean that is being reviewed or is under way.
  $effect(() => {
    if ((appsState.apps === null || appsState.stale) && !appsState.loading && !appsState.error && !appsState.paused && !busy && !preview.plan) {
      untrack(loadApps);
    }
  });

  const total = (app: api.AppView) => app.size + app.dataSize;
  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const byName = (a: api.AppView, b: api.AppView) => a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });

  /** Not opened for six months, as far as the system knows. */
  const HALF_YEAR = 182 * 86_400;
  const unused = (app: api.AppView) => app.lastUsed !== null && !app.running && app.lastUsed < Date.now() / 1000 - HALF_YEAR;
  const removable = (app: api.AppView) => app.removal !== "none" || mustQuit(app);
  const counts = $derived({
    all: appsState.apps?.length ?? 0,
    removable: appsState.apps?.filter(removable).length ?? 0,
    unused: appsState.apps?.filter(unused).length ?? 0,
  });
  /** Windows does not tell when an app was last used: no column full of "unknown". */
  const knowsUse = $derived(appsState.apps?.some((a) => a.lastUsed !== null) ?? false);
  const filters = $derived<{ value: Show; label: string }[]>([
    { value: "all", label: t("All ({count})", { count: formatCount(counts.all) }) },
    { value: "removable", label: t("Can be uninstalled ({count})", { count: formatCount(counts.removable) }) },
    ...(knowsUse ? [{ value: "unused" as const, label: t("Not used for 6 months ({count})", { count: formatCount(counts.unused) }) }] : []),
  ]);

  const shown = $derived.by(() => {
    const q = plain(query.trim());
    const wanted = show === "removable" ? removable : show === "unused" && knowsUse ? unused : () => true;
    const list = (appsState.apps ?? []).filter((a) => wanted(a) && (!q || plain(`${a.name} ${a.publisher ?? ""}`).includes(q)));
    if (sort === "name") return list.sort(byName);
    // Least recently used first; apps with no known date go last.
    if (sort === "used") return list.sort((a, b) => (a.lastUsed ?? Infinity) - (b.lastUsed ?? Infinity) || byName(a, b));
    return list.sort((a, b) => total(b) - total(a) || byName(a, b));
  });
  const sums = $derived({
    apps: shown.reduce((s, a) => s + a.size, 0),
    data: shown.reduce((s, a) => s + a.dataSize, 0),
  });

  /** Why an app cannot be removed, as a sentence. */
  function reasonText(app: api.AppView): string {
    const text = app.reason ? tb(app.reason) : t("Cannot be removed from here");
    return text.charAt(0).toUpperCase() + text.slice(1);
  }

  /** The engine reports 0 for data it was not allowed to measure. */
  const dataText = (size: number) => (size > 0 ? formatBytes(size) : t("size unknown"));
  /** Something to know about the app: why its data is left out, or a note on a removable one. */
  const remark = (app: api.AppView) => (app.dataReason ? tb(app.dataReason) : app.reason && app.removal !== "none" ? reasonText(app) : "");
  const inFinder = (app: api.AppView) => app.removal === "none" && !!app.path && !!app.reason?.includes("remove it in Finder");

  function toggle(id: string) {
    if (open.has(id)) open.delete(id);
    else open.add(id);
  }

  // ── Uninstall ──────────────────────────────────────────────────────────────
  let askingId = $state<string | null>(null);
  // Looked up again, so that the dialog notices when the app was quit.
  const asking = $derived(appsState.apps?.find((a) => a.id === askingId) ?? null);
  const mustQuit = (app: api.AppView) => app.removal === "none" && app.reason === api.QUIT_FIRST;
  let withData = $state(false);
  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    if (dialog && !dialog.open) dialog.showModal();
  });

  /** Spacerise asks the app to quit once; if it stays open, the user does it. */
  let quitting = $state(false);
  let stayedOpen = $state(false);
  /** The list from before the app closed: until there is a new one, it still says "running". */
  let listBeforeQuit = $state<api.AppView[] | null>(null);
  const hasQuit = $derived(listBeforeQuit !== null && listBeforeQuit === appsState.apps);
  // Closing the dialog, or leaving the page, ends the wait.
  let attempt = 0;
  $effect(() => () => void attempt++);
  const offerQuit = $derived(asking !== null && mustQuit(asking) && !stayedOpen && canAskToQuit(asking));

  function closed() {
    attempt++;
    askingId = null;
  }

  async function quitAndGoOn(app: api.AppView) {
    const mine = ++attempt;
    quitting = true;
    const quit = await quitAndWait(app, () => mine === attempt);
    if (mine !== attempt) return;
    quitting = false;
    stayedOpen = true;
    // The list then says that it can go, and the dialog shows what to remove.
    if (quit) {
      listBeforeQuit = appsState.apps;
      loadApps();
    }
  }

  function ask(app: api.AppView) {
    withData = false;
    quitting = false;
    stayedOpen = false;
    listBeforeQuit = null;
    askingId = app.id;
  }

  /** Removed by its uninstaller or by Windows, not by Spacerise. */
  const byOthers = (app: api.AppView) => app.removal === "uninstaller" || app.removal === "store";

  function review() {
    const app = asking;
    dialog?.close();
    if (app && byOthers(app)) start(app);
    else if (app) reviewUninstall(app, withData && app.data.length > 0);
  }

  function next() {
    if (!asking) return;
    if (!mustQuit(asking)) review();
    else if (quitting) return;
    else if (offerQuit) quitAndGoOn(asking);
    else if (!appsState.loading) loadApps();
  }

  let opening = $state("");

  async function start(app: api.AppView) {
    if (opening) return;
    opening = app.id;
    opened = null;
    removed = null;
    notice.error = "";
    try {
      const result = await api.startUninstall(app.id);
      if (result === "removed") gone(app);
      else opened = { app, page: result === "systemPage" };
    } catch (e) {
      const message = api.errorMessage(e);
      // The user said no when Windows asked for permission.
      if (message !== "cancelled") notice.error = t("Could not uninstall {name}: {error}", { name: app.name, error: tb(message) });
    } finally {
      opening = "";
    }
  }

  function gone(app: api.AppView) {
    appGone(app.id);
    removed = { id: app.id, name: app.name, left: null, cleans: preview.cleans };
    if (opened?.app.id === app.id) opened = null;
    lookForRest(app);
  }

  /** Uninstallers often leave the app's data behind: look for it, so that the user need not. */
  async function lookForRest(app: api.AppView) {
    // An uninstaller takes its app off the list before it is done with the files.
    for (const wait of [2000, 6000, 15000]) {
      await new Promise((done) => setTimeout(done, wait));
      if (removed?.id !== app.id) return;
      try {
        const left = await api.leftBehind(app.id);
        if (removed?.id !== app.id) return;
        if (left) {
          removed.left = left;
          return;
        }
      } catch {
        return; // Smart Clean finds it later.
      }
    }
  }

  let checking = false;
  async function check() {
    if (!opened || checking) return;
    checking = true;
    const { app } = opened;
    try {
      if (!(await api.appInstalled(app.id))) gone(app);
    } catch {
      // Asked again soon; "Refresh" shows what is wrong.
    } finally {
      checking = false;
    }
  }

  // The app leaves the list as soon as its uninstaller is done. Behind a page of the system
  // it is enough to look when the user comes back.
  $effect(() => {
    if (!opened || opened.page) return;
    const timer = setInterval(check, 2000);
    return () => clearInterval(timer);
  });
</script>

<svelte:window onfocus={check} />

<section class="page">
  <header>
    <div>
      <h1>{t("Applications")}</h1>
      <p class="muted">{t("See how much space each app takes, with the data it keeps, and remove the ones you don't need.")}</p>
    </div>
    {#if appsState.apps}
      <button class="btn" aria-disabled={appsState.loading} onclick={() => appsState.loading || loadApps()}>{t("Refresh")}</button>
    {/if}
  </header>

  {#if appsState.error}
    <div class="card state" role="alert">
      <Icon name="alert" />
      <span class="grow">{t("Could not list the applications: {error}", { error: tb(appsState.error) })}</span>
      <button class="btn" onclick={loadApps}>{t("Try again")}</button>
    </div>
  {/if}

  {#if appsState.loading && !appsState.apps}
    <div class="card state" role="status">
      <div class="spinner" aria-hidden="true"></div>
      <span class="grow">
        <strong>{t("Measuring your applications…")}</strong><br />
        <span class="muted">{t("The first time can take a minute.")}</span>
      </span>
      <button class="btn" onclick={cancelApps}>{t("Cancel")}</button>
    </div>
  {:else if !appsState.apps && !appsState.error}
    <div class="card state">
      <Icon name="apps" />
      <span class="grow">{busy ? t("Something else is running. The list appears when it ends.") : t("The list was not loaded.")}</span>
      <button class="btn" onclick={loadApps}>{t("Show applications")}</button>
    </div>
  {/if}

  {#if appsState.apps?.length === 0 && !appsState.loading}
    <EmptyState icon="apps" heading={t("No applications found")} body={t("Spacerise found no installed apps that it can show.")} />
  {:else if appsState.apps && appsState.apps.length > 0}
    <div class="controls">
      <input type="search" class="find" bind:value={query} placeholder={t("Find an app")} aria-label={t("Find an app")} />
      <label>
        {t("Sort by")}
        <select bind:value={sort}>
          <option value="size">{t("Size")}</option>
          <option value="name">{t("Name")}</option>
          {#if knowsUse}<option value="used">{t("Least recently used")}</option>{/if}
        </select>
      </label>
      {#if appsState.loading}<span class="muted small" role="status">{t("Updating…")}</span>{/if}
    </div>

    <div class="filters" role="group" aria-label={t("Which apps to show")}>
      {#each filters as filter (filter.value)}
        <button class:active={show === filter.value} aria-pressed={show === filter.value} onclick={() => (show = filter.value)}>{filter.label}</button>
      {/each}
    </div>

    <p class="muted small" aria-live="polite">
      {tn(shown.length, "{count} app", "{count} apps", { count: formatCount(shown.length) })} ·
      {sums.data > 0
        ? t("{total} in total: {apps} apps, {data} their data", { total: formatBytes(sums.apps + sums.data), apps: formatBytes(sums.apps), data: formatBytes(sums.data) })
        : t("{total} in total", { total: formatBytes(sums.apps) })}
    </p>

    {#if removed}
      {@const left = removed.cleans === preview.cleans ? removed.left : null}
      <p class="note" role="status">
        <Icon name="check" size={14} />
        <span class="grow">
          {t("{name} uninstalled", { name: removed.name })}{#if left}. {tn(left.count, "It left {count} folder with its data ({size}).", "It left {count} folders with its data ({size}).", { count: formatCount(left.count), size: formatBytes(left.size) })}{/if}
        </span>
        {#if left}<button class="btn small" disabled={preview.loading} onclick={() => removed && reviewLeftBehind(removed.id)}>{t("Review…")}</button>{/if}
        <button class="btn small ghost" aria-label={t("Dismiss")} onclick={() => (removed = null)}><Icon name="x" size={14} /></button>
      </p>
    {/if}

    {#if shown.length === 0}
      <div class="card none muted">
        <p>{query.trim() ? t("No app is named like “{query}”.", { query: query.trim() }) : t("No apps here.")}</p>
        {#if show !== "all" || query}
          <button class="btn small" onclick={() => ((show = "all"), (query = ""))}>{t("Show all apps")}</button>
        {/if}
      </div>
    {:else}
      <ul class="card apps">
        {#each shown as app, i (app.id)}
          {@const isOpen = open.has(app.id)}
          <li>
            <div class="row">
              <button class="main" class:by-used={sort === "used" && knowsUse} class:no-dates={!knowsUse} onclick={() => toggle(app.id)} aria-expanded={isOpen} aria-controls={isOpen ? `${uid}-${i}` : undefined}>
                <span class="chevron" class:down={isOpen}><Icon name="chevron" size={14} /></span>
                <span class="who">
                  <span class="title">
                    <span class="name" title={app.name}>{app.name}</span>
                    {#if app.running}<span class="badge safe">{t("Open now")}</span>{/if}
                  </span>
                  <span class="muted small sub">{[app.version, app.publisher].filter(Boolean).join(" · ")}</span>
                </span>
                <span class="sizes">
                  <strong>{total(app) > 0 ? formatBytes(total(app)) : "—"}</strong>
                  <span class="muted small parts">{total(app) === 0 ? t("size unknown") : app.data.length === 0 ? t("app only") : app.dataSize > 0 ? t("app {app} · data {data}", { app: formatBytes(app.size), data: formatBytes(app.dataSize) }) : t("app {app} · data of unknown size", { app: formatBytes(app.size) })}</span>
                </span>
                {#if knowsUse}
                  <span class="used">
                    <span class="muted small">{t("Last used")}</span>
                    <span class="small">{app.lastUsed === null ? t("unknown") : formatDate(app.lastUsed)}</span>
                  </span>
                {/if}
              </button>
              <span class="action">
                {#if app.removal === "trash" || byOthers(app) || mustQuit(app)}
                  <button class="btn small" aria-label={t("Uninstall {name}…", { name: app.name })} aria-disabled={opening !== ""} onclick={() => opening || ask(app)}>
                    {opening === app.id ? t("Uninstalling…") : t("Uninstall…")}
                  </button>
                {:else if app.removal === "system"}
                  <button class="btn small" aria-label={t("Open the uninstaller of {name}", { name: app.name })} aria-disabled={opening !== ""} onclick={() => start(app)}>
                    {opening === app.id ? t("Opening…") : t("Open uninstaller")}
                  </button>
                {:else}
                  <span class="muted small why"><Icon name="lock" size={12} /> {reasonText(app)}</span>
                  {#if inFinder(app) && app.path}
                    {@const appPath = app.path}
                    <button class="btn small" aria-label="{revealLabel()}: {app.name}" onclick={() => showInFileManager(appPath)}>{revealLabel()}</button>
                  {/if}
                {/if}
              </span>
            </div>
            {#if opened?.app.id === app.id}
              <p class="note" role="status">
                <Icon name="reveal" size={14} />
                <span class="grow">
                  {opened.page
                    ? t("To remove {name}, look for it in the window that opened. The list updates when you come back.", { name: app.name })
                    : t("The uninstaller of {name} has started. The app leaves this list as soon as it is done.", { name: app.name })}
                </span>
                <button class="btn small ghost" aria-label={t("Dismiss")} onclick={() => (opened = null)}><Icon name="x" size={14} /></button>
              </p>
            {/if}
            {#if isOpen}
              <div class="paths" id="{uid}-{i}">
                {#if app.path}
                  <div class="path-row">
                    <span class="kind">{t("App")}</span>
                    <span class="mono path">{shortPath(app.path, ui.home)}</span>
                    <span class="num">{dataText(app.size)}</span>
                    {@render reveal(app.path)}
                  </div>
                {/if}
                {#each app.data as data (data.path)}
                  <div class="path-row">
                    <span class="kind">{t("Data")}</span>
                    <span class="mono path">{shortPath(data.path, ui.home)}</span>
                    <span class="num">{dataText(data.size)}</span>
                    {@render reveal(data.path)}
                  </div>
                {:else}
                  {#if !remark(app)}<p class="muted small">{t("No data folders found for this app.")}</p>{/if}
                {/each}
                {#if app.startupItems.length > 0}
                  <p class="muted small services">
                    <span>{t("It also starts by itself: {names}. These background services stay if you remove the app.", { names: app.startupItems.join(", ") })}</span>
                    <button class="btn small" onclick={openStartupPage}>{t("Startup")}</button>
                  </p>
                {/if}
                {#if remark(app)}<p class="muted small">{remark(app)}</p>{/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>

{#snippet reveal(path: string)}
  <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {path}" onclick={() => showInFileManager(path)}>
    <Icon name="reveal" size={14} />
  </button>
{/snippet}

{#if asking}
  <dialog bind:this={dialog} onclose={closed} aria-labelledby="uninstall-title">
    <div class="sheet">
      <h2 id="uninstall-title">{t("Uninstall {name}?", { name: asking.name })}</h2>
      {#if mustQuit(asking)}
        <p class="warn" role="status"><Icon name="alert" size={14} /> <span>
            {quitting
              ? t("Waiting for {name} to close. If it asks whether to save, answer in its window.", { name: asking.name })
              : offerQuit
                ? t("{name} is open. Spacerise can ask it to quit, like choosing Quit in its menu: if you have unsaved work, it asks you first.", { name: asking.name })
                : appsState.loading
                  ? t("Checking…")
                  : hasQuit
                    ? t("{name} is closed. Check again to go on.", { name: asking.name })
                    : t("{name} is open. Save your work and quit it, then check again.", { name: asking.name })}
          </span></p>
        {#if appsState.error}<p class="warn" role="alert">{t("Could not list the applications: {error}", { error: tb(appsState.error) })}</p>{/if}
      {:else if byOthers(asking)}
        {#if asking.running}
          <p class="warn"><Icon name="alert" size={14} /> <span>{t("{name} is open: save your work first.", { name: asking.name })}</span></p>
        {/if}
        <p>
          {asking.removal === "store"
            ? t("Windows removes it at once, together with its data, and closes it if it is open.")
            : t("Its own uninstaller starts right away. Windows may ask for your permission, and some programs ask a question or two.")}
        </p>
        <p class="muted">{t("Spacerise cannot undo this: to have the app back you install it again.")}</p>
      {:else}
        {#if asking.data.length > 0}
          <fieldset>
            <legend class="muted">{t("What should go to the Trash?")}</legend>
            <label class="choice">
              <input type="radio" name="with-data" checked={!withData} onchange={() => (withData = false)} />
              <span>
                <strong>{t("Only the app")}</strong> · {formatBytes(asking.size)}<br />
                <span class="muted">{t("Keeps its settings and documents, in case you install it again.")}</span>
              </span>
            </label>
            <label class="choice">
              <input type="radio" name="with-data" checked={withData} onchange={() => (withData = true)} />
              <span>
                <strong>{t("The app and its data")}</strong> · {asking.dataSize > 0 ? formatBytes(total(asking)) : t("{size} and data of unknown size", { size: formatBytes(asking.size) })}<br />
                <span class="muted">{t("Also its settings, caches and anything you saved only inside the app.")}</span>
              </span>
            </label>
          </fieldset>
        {/if}
        {#if remark(asking)}<p class="muted">{remark(asking)}</p>{/if}
        {#if asking.startupItems.length > 0}
          <p class="muted">{t("It also starts by itself: {names}. These background services stay: turn them off in Memory, under Startup.", { names: asking.startupItems.join(", ") })}</p>
        {/if}
        <p class="muted">{t("Next you see the exact list. Nothing moves until you confirm it, and you can put everything back from the Trash.")}</p>
      {/if}
      <div class="actions">
        <button class="btn" onclick={() => dialog?.close()}>{t("Cancel")}</button>
        <!-- One button for both steps, so that the keyboard stays on it when the app was quit. -->
        <button class="btn primary" aria-disabled={mustQuit(asking) && (quitting || appsState.loading)} onclick={next}>
          {byOthers(asking) ? t("Uninstall") : !mustQuit(asking) ? t("Review…") : quitting ? t("Quitting…") : appsState.loading ? t("Checking…") : offerQuit ? t("Quit {name} and continue", { name: asking.name }) : t("Check again")}
        </button>
      </div>
    </div>
  </dialog>
{/if}

<style>
  .page {
    padding: 28px 32px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 1000px;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  p {
    margin: 0;
  }

  header p {
    margin-top: 4px;
  }

  .small {
    font-size: 12px;
  }

  .grow {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .state {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px 18px;
  }

  .spinner {
    width: 26px;
    height: 26px;
    flex-shrink: 0;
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

  .controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
  }

  .controls label {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .find {
    flex: 0 1 280px;
    min-width: 160px;
  }

  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: 8px;
    background: var(--accent-soft);
    font-size: 13px;
  }

  .none {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px;
    text-align: center;
    overflow-wrap: anywhere;
  }

  .apps {
    list-style: none;
    margin: 0;
    padding: 4px 0;
  }

  .apps li {
    content-visibility: auto;
    contain-intrinsic-height: auto 56px;
  }

  .apps li + li {
    border-top: 1px solid var(--border);
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 170px;
    align-items: center;
    gap: 12px;
    padding-right: 16px;
  }

  .row:hover {
    background: var(--surface-2);
  }

  .main {
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) 190px 90px;
    align-items: center;
    gap: 12px;
    padding: 9px 0 9px 14px;
    border: 0;
    background: none;
    text-align: left;
    outline-offset: -2px;
  }

  .main.no-dates {
    grid-template-columns: 14px minmax(0, 1fr) 190px;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .filters button {
    padding: 4px 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    color: var(--text-muted);
    font-size: 13px;
  }

  .filters button:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .filters button.active {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .chevron {
    display: grid;
    color: var(--text-muted);
  }

  .chevron.down {
    transform: rotate(90deg);
  }

  .who,
  .sizes,
  .used {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .name {
    font-weight: 600;
  }

  .name,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sizes,
  .used {
    align-items: flex-end;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  li > .note {
    margin: 0 16px 10px 40px;
  }

  .parts {
    white-space: normal;
    text-align: right;
  }

  .action {
    padding: 8px 0;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
    text-align: right;
  }

  .why :global(svg) {
    vertical-align: -1px;
  }

  .paths {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 2px 16px 10px 40px;
  }

  .services {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    padding-top: 6px;
  }

  .path-row {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) auto 34px;
    align-items: center;
    gap: 10px;
    font-size: 12.5px;
  }

  .kind {
    color: var(--text-muted);
  }

  .path {
    overflow-wrap: anywhere;
    user-select: text;
  }

  .num {
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 960px) {
    .page {
      padding: 22px 20px;
    }

    .row {
      grid-template-columns: minmax(0, 1fr) 128px;
    }

    .main,
    .main.no-dates {
      grid-template-columns: 14px minmax(0, 1fr) auto;
      gap: 2px 10px;
    }

    /* Room for one column: the one the list is sorted by, or the size. */
    .main:not(.by-used) .used,
    .main.by-used .sizes {
      display: none;
    }

    .action .btn {
      white-space: normal;
    }
  }

  dialog {
    width: min(500px, calc(100vw - 48px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-dialog);
  }

  dialog::backdrop {
    background: var(--backdrop);
  }

  .sheet {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 22px 24px;
  }

  h2 {
    overflow-wrap: anywhere;
  }

  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0 0 8px;
  }

  .choice {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .choice input {
    flex-shrink: 0;
    margin-top: 3px;
  }

  .warn {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--review-soft);
    color: var(--review);
    font-size: 13px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
