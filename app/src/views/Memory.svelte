<script lang="ts" module>
  import * as api from "../lib/api";

  // Kept while the app is open: coming back shows the last answer at once, then the new one.
  let report = $state<api.MemoryReport | null>(null);
</script>

<script lang="ts">
  import { t, th, tb } from "../lib/i18n.svelte";
  import Icon from "../components/Icon.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import UsageBar from "../components/UsageBar.svelte";
  import StartupList from "../components/StartupList.svelte";
  import { formatBytes, formatPercent } from "../lib/format";
  import { memoryOptions, ui } from "../lib/app.svelte";

  let error = $state("");
  let showBackground = $state(false);
  let confirming = $state<api.AppMemory | null>(null);
  let confirmAction = $state<"quit" | "stop">("quit");
  const tab = $derived(memoryOptions.tab);
  let quitting = $state("");
  let message = $state("");
  let failed = $state(false);
  let dialog = $state<HTMLDialogElement>();

  async function refresh() {
    try {
      report = await api.memoryStatus(60);
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
    }
  }

  // Live view: refresh every 3 seconds while the page is open.
  $effect(() => {
    refresh();
    const timer = setInterval(refresh, 3000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (confirming) dialog?.showModal();
  });

  const apps = $derived(report ? report.apps.filter((a) => showBackground || !a.background).slice(0, 25) : []);
  const largest = $derived(apps.length ? apps[0].memory : 1);
  const pressure = $derived(
    report && report.status.total > 0 ? report.status.available / report.status.total : 1,
  );
  const monitorName = $derived(
    t(ui.os === "macos" ? "Activity Monitor" : ui.os === "windows" ? "Task Manager" : "your system monitor"),
  );

  function ask(app: api.AppMemory, action: "quit" | "stop") {
    if (quitting === app.name) return;
    confirmAction = action;
    confirming = app;
  }

  async function quit() {
    const app = confirming;
    if (!app) return;
    const action = confirmAction;
    dialog?.close();
    confirming = null;
    quitting = app.name;
    message = "";
    failed = false;
    try {
      if (action === "stop") {
        await api.stopApplication(app);
        message = t("{name} was stopped. If it starts again by itself, turn it off in Startup.", { name: app.name });
      } else {
        await api.quitApplication(app);
        message = t("{name} was asked to quit. If it has unsaved work, check its window.", { name: app.name });
      }
      setTimeout(refresh, 1500);
    } catch (e) {
      failed = true;
      message = t(action === "stop" ? "Could not stop {name}: {error}" : "Could not quit {name}: {error}", { name: app.name, error: tb(api.errorMessage(e)) });
    } finally {
      quitting = "";
    }
  }
</script>

<section class="page">
  <header>
    <h1>{t("Memory")}</h1>
    <p class="muted">{t("Which apps use your RAM. Quitting the ones you are not using is what really frees memory.")}</p>
  </header>

  <!-- The startup tab has its own. -->
  {#if tab === "apps"}
    <PageStatus running={quitting !== ""} start={t(confirmAction === "stop" ? "Stopping…" : "Quitting…")} end={failed ? "" : message} />
  {/if}
  {#if error}<p class="error" role="alert">{tb(error)}</p>{/if}

  {#if report}
    {@const s = report.status}
    <div class="card gauge">
      <div class="numbers">
        <div>
          <span class="big">{formatBytes(s.used)}</span>
          <span class="muted">{t("used of {total} ({percent})", { total: formatBytes(s.total), percent: formatPercent(s.used, s.total) })}</span>
        </div>
        <span class="badge {pressure < 0.1 ? 'caution' : pressure < 0.25 ? 'review' : 'safe'}">
          {t(pressure < 0.1 ? "Memory is tight" : pressure < 0.25 ? "Getting full" : "Plenty available")}
        </span>
      </div>
      <UsageBar used={s.used} total={s.total} height={10} />
      <div class="sub muted">
        <span>{@html th("<strong>{size}</strong> available", { size: formatBytes(s.available) })}</span>
        {#if s.swapTotal > 0}<span>{t("Swap: {used} of {total}", { used: formatBytes(s.swapUsed), total: formatBytes(s.swapTotal) })}</span>{/if}
      </div>
    </div>

    <div class="tabs" role="group" aria-label={t("Memory")}>
      <button aria-pressed={tab === "apps"} class:active={tab === "apps"} onclick={() => (memoryOptions.tab = "apps")}>{t("Running apps")}</button>
      <button aria-pressed={tab === "startup"} class:active={tab === "startup"} onclick={() => (memoryOptions.tab = "startup")}>{t("Startup")}</button>
    </div>

    {#if tab === "startup"}
      <StartupList />
    {:else}
    <div class="toolbar">
      <h2>{t("Apps using the most memory")}</h2>
      {#if ui.os === "macos"}
        <label class="toggle"><input type="checkbox" bind:checked={showBackground} /> {t("Show background processes")}</label>
      {/if}
    </div>

    {#if message}<p class="note" class:failed role={failed ? "alert" : undefined}><Icon name={failed ? "alert" : "check"} size={14} /> {message}</p>{/if}

    <ul class="card apps">
      {#each apps as app (app.name)}
        <li>
          <span class="name" title={app.name}>{app.name}</span>
          <span class="share"><span class="fill" style:width="{(app.memory / largest) * 100}%"></span></span>
          <span class="mem">{formatBytes(app.memory)}</span>
          <span class="procs muted">{app.pids.length > 1 ? t("{count} processes", { count: app.pids.length }) : ""}</span>
          <span class="action">
            {#if app.canQuit}
              <button class="btn small" aria-disabled={quitting === app.name} aria-label={t("Quit {name}", { name: app.name })} onclick={() => ask(app, "quit")}>
                {quitting === app.name ? t("Quitting…") : t("Quit")}
              </button>
            {:else if app.canStop}
              <button class="btn small" aria-disabled={quitting === app.name} aria-label={t("Stop {name}", { name: app.name })} onclick={() => ask(app, "stop")} title={tb(app.note ?? "")}>
                {quitting === app.name ? t("Stopping…") : t("Stop")}
              </button>
            {:else}
              <span class="muted small" title={tb(app.note ?? "")}>{tb(app.note ?? "")}</span>
            {/if}
          </span>
        </li>
      {/each}
    </ul>

    <p class="muted small explain">
      <Icon name="shield" size={14} />
      {t("Spacerise never touches system processes. Apps are asked to quit, exactly like choosing Quit in their menu, so they can ask you to save; background processes are asked to stop. “RAM cleaner” tricks are left out on purpose: your system uses free memory as a cache and manages it better than any purge.")}
      {#if !report.quitSupported}{t("Here apps are stopped with a normal end signal: save your work first, or quit them from the app or {monitor}.", { monitor: monitorName })}{/if}
    </p>
    {/if}
  {:else if !error}
    <p class="muted">{t("Reading memory…")}</p>
  {/if}
</section>

{#if confirming}
  <dialog bind:this={dialog} onclose={() => (confirming = null)} aria-labelledby="quit-title">
    <div class="sheet">
      <h2 id="quit-title">{t(confirmAction === "stop" ? "Stop {name}?" : "Quit {name}?", { name: confirming.name })}</h2>
      <p class="muted">
        {#if confirmAction === "stop"}
          {t("{name} will be asked to stop now. If it is set to start by itself, it may come back later: turn it off in Startup to stop it for good.", { name: confirming.name })}
        {:else}
          {t("{name} will be asked to quit, like choosing Quit in its menu. If you have unsaved work, it will ask you first.", { name: confirming.name })}
        {/if}
        {@html th("This frees about <strong>{size}</strong>.", { size: formatBytes(confirming.memory) })}
      </p>
      <div class="actions">
        <button class="btn" onclick={() => dialog?.close()}>{t("Cancel")}</button>
        <button class="btn primary" onclick={quit}>{t(confirmAction === "stop" ? "Stop {name}" : "Quit {name}", { name: confirming.name })}</button>
      </div>
    </div>
  </dialog>
{/if}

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

  .gauge {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px 20px;
  }

  .numbers {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    flex-wrap: wrap;
  }

  .big {
    font-size: 26px;
    font-weight: 700;
    margin-right: 8px;
  }

  .sub {
    display: flex;
    justify-content: space-between;
    font-size: 13px;
  }

  .sub :global(strong) {
    color: var(--text);
  }

  .tabs {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--surface-2);
    width: fit-content;
    margin-top: 4px;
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

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 12px;
    justify-content: space-between;
    align-items: center;
    margin-top: 6px;
  }

  .toolbar h2 {
    font-size: 15px;
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .apps {
    list-style: none;
    margin: 0;
    padding: 4px 0;
  }

  .apps li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 120px 76px 96px 170px;
    align-items: center;
    gap: 12px;
    padding: 7px 16px;
  }

  @media (max-width: 900px) {
    .apps li {
      grid-template-columns: minmax(0, 1fr) 76px 110px;
      gap: 0 12px;
    }

    .apps .share {
      display: none;
    }

    .apps .procs {
      grid-area: 2 / 1;
    }

    .apps .procs:empty {
      display: none;
    }

    .apps .action {
      grid-column: 3;
      grid-row: 1;
      white-space: normal;
      text-align: right;
    }
  }

  .apps li:hover {
    background: var(--surface-2);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }

  .share {
    height: 6px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .mem {
    text-align: right;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .procs,
  .small {
    font-size: 12px;
  }

  .action {
    display: flex;
    justify-content: flex-end;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--safe);
    font-size: 13px;
  }

  .note.failed {
    color: var(--danger);
  }

  .explain {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 0;
  }

  .error {
    color: var(--danger);
  }

  dialog {
    width: min(460px, calc(100vw - 48px));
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
    gap: 12px;
    padding: 22px 24px;
  }

  .sheet p {
    margin: 0;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
