<script lang="ts" module>
  import * as api from "../lib/api";

  // Kept while the app is open: coming back shows the last answer at once, then the new one.
  let settings = $state<api.SettingsView | null>(null);
</script>

<script lang="ts">
  import { i18n, LANGUAGES, setLanguage, t, tb } from "../lib/i18n.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { check, setAutoCheck } from "../lib/check.svelte";
  import Icon from "../components/Icon.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import { shortPath } from "../lib/format";
  import { revealLabel, scanState, showInFileManager, ui } from "../lib/app.svelte";

  let error = $state("");

  $effect(() => {
    api
      .getSettings()
      .then((s) => (settings = s))
      .catch((e) => (error = api.errorMessage(e)));
  });

  async function add() {
    const picked = await open({ directory: true, multiple: false, title: t("Folder Spacerise must never clean") });
    if (typeof picked !== "string") return;
    try {
      settings = await api.protectFolder(picked);
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
    }
  }

  async function setAsk(box: HTMLInputElement) {
    const ask = box.checked;
    try {
      settings = await api.setForceWithoutAsking(!ask);
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
      box.checked = !ask;
    }
  }

  let forgotten = $state(false);

  async function setHistory(box: HTMLInputElement) {
    const keep = box.checked;
    try {
      settings = await api.setKeepScanHistory(keep);
      forgotten = false;
      if (!keep && scanState.summary) scanState.summary.changes = null;
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
      // It may be off already, with only the old history still there.
      settings = await api.getSettings().catch(() => settings);
      box.checked = settings?.keepScanHistory ?? !keep;
    }
  }

  async function forget() {
    try {
      await api.forgetScanHistory();
      forgotten = true;
      if (scanState.summary) scanState.summary.changes = null;
    } catch (e) {
      error = api.errorMessage(e);
    }
  }

  async function remove(path: string) {
    try {
      settings = await api.unprotectFolder(path);
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
    }
  }
</script>

<section class="page">
  <header>
    <h1>{t("Settings")}</h1>
  </header>

  <PageStatus running={forgotten} start={t("Done. The next scan starts a new history.")} />
  {#if error}<p class="error" role="alert">{tb(error)}</p>{/if}

  <section class="card block">
    <h2 id="language-title">{t("Language")}</h2>
    <div class="segmented" role="group" aria-labelledby="language-title">
      {#each LANGUAGES as lang (lang.value)}
        <button
          aria-pressed={i18n.setting === lang.value}
          class:active={i18n.setting === lang.value}
          onclick={() => setLanguage(lang.value)}
        >
          {lang.value === "system" ? t("Same as the system") : lang.label}
        </button>
      {/each}
    </div>
  </section>

  <section class="card block">
    <h2>{t("Automatic check")}</h2>
    <label class="toggle">
      <input type="checkbox" checked={check.auto} onchange={(e) => setAutoCheck(e.currentTarget.checked)} />
      <span>
        {t("Check by itself when I open Spacerise")}<br />
        <span class="muted">{t("At most twice a day. It only looks: nothing is removed until you confirm.")}</span>
      </span>
    </label>
  </section>

  <section class="card block">
    <div class="block-head">
      <div>
        <h2>{t("Protected folders")}</h2>
        <p class="muted">
          {t("Spacerise never cleans these folders, anything inside them, or any folder that contains them: not with Smart Clean, not from the space map, not with the finders. They still appear in scans.")}
        </p>
      </div>
      <button class="btn primary" onclick={add}><Icon name="plus" size={16} /> {t("Add folder…")}</button>
    </div>
    {#if settings && settings.protected.length > 0}
      <ul class="list">
        {#each settings.protected as path (path)}
          <li>
            <span class="shield"><Icon name="shield" size={16} /></span>
            <span class="mono path" title={path}>{shortPath(path, ui.home)}</span>
            <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {path}" onclick={() => showInFileManager(path)}>
              <Icon name="reveal" size={14} />
            </button>
            <button class="btn small" aria-label={t("Remove {name}", { name: path })} onclick={() => remove(path)}>{t("Remove")}</button>
          </li>
        {/each}
      </ul>
    {:else if settings}
      <p class="empty muted">{t("No protected folders yet. Add the ones you care about most, for example a photo archive.")}</p>
    {/if}
  </section>

  {#if settings}
    <section class="card block">
      <h2>{t("Clean anyway")}</h2>
      <label class="toggle">
        <input type="checkbox" checked={!settings.forceWithoutAsking} onchange={(e) => setAsk(e.currentTarget)} />
        <span>
          {t("Ask before cleaning skipped items anyway")}
          <span class="muted">— {t("when off, Clean anyway starts right away if items go to the Trash. Permanent deletion always asks.")}</span>
        </span>
      </label>
    </section>
  {/if}

  {#if settings}
    <section class="card block">
      <h2>{t("Scan history")}</h2>
      <label class="toggle">
        <input type="checkbox" checked={settings.keepScanHistory} onchange={(e) => setHistory(e.currentTarget)} />
        <span>
          {t("Show what changed over time")}
          <span class="muted">— {t("keeps the sizes of the larger folders after each scan (nothing about files), the free space of your disks, and the list of your apps and startup programs, on this computer only.")}</span>
        </span>
      </label>
      {#if settings.keepScanHistory}
        <div class="row-inline">
          <button class="btn small" onclick={forget} disabled={forgotten}>{t("Forget scan history")}</button>
          {#if forgotten}<span class="muted">{t("Done. The next scan starts a new history.")}</span>{/if}
        </div>
      {/if}
    </section>
  {/if}

  <section class="card block">
    <h2>{t("Privacy")}</h2>
    <p class="muted">
      {t("Spacerise works 100% offline. It has no telemetry, no analytics and no update checks, and it sends nothing to any server.")}
    </p>
  </section>

  {#if settings}
    <section class="card block">
      <h2>{t("Files Spacerise keeps")}</h2>
      <dl>
        {#if settings.logFile}
          <dt>{t("Clean log")}</dt>
          <dd class="mono">{shortPath(settings.logFile, ui.home)}</dd>
        {/if}
        {#if settings.settingsFile}
          <dt>{t("Settings")}</dt>
          <dd class="mono">{shortPath(settings.settingsFile, ui.home)}</dd>
        {/if}
        <dt>{t("Version")}</dt>
        <dd>{ui.version}</dd>
      </dl>
    </section>
  {/if}
</section>

<style>
  .page {
    padding: 28px 32px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 900px;
  }

  .segmented {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 10px;
    background: var(--surface-2);
    align-self: flex-start;
  }

  .segmented button {
    border: 0;
    background: none;
    padding: 6px 14px;
    border-radius: 8px;
    color: var(--text-muted);
    font: inherit;
  }

  .segmented button:hover {
    color: var(--text);
  }

  .segmented button.active {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
  }

  .row-inline {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .block {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .block h2 {
    font-size: 15px;
  }

  .block p {
    margin: 4px 0 0;
  }

  .block-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
  }

  .shield {
    display: grid;
    color: var(--safe);
  }

  .list li + li {
    border-top: 1px solid var(--border);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .empty {
    margin: 0;
    font-size: 13px;
  }

  dl {
    display: grid;
    grid-template-columns: 110px 1fr;
    gap: 6px 12px;
    margin: 0;
    font-size: 13px;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .error {
    color: var(--danger);
  }

  .toggle {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    font-size: 13px;
  }

  .toggle input {
    margin-top: 2px;
  }
</style>
