<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import Icon from "../components/Icon.svelte";
  import * as api from "../lib/api";
  import { shortPath } from "../lib/format";
  import { revealLabel, scanState, ui } from "../lib/app.svelte";

  let settings = $state<api.SettingsView | null>(null);
  let error = $state("");

  $effect(() => {
    api
      .getSettings()
      .then((s) => (settings = s))
      .catch((e) => (error = api.errorMessage(e)));
  });

  async function add() {
    const picked = await open({ directory: true, multiple: false, title: "Folder Spacerise must never clean" });
    if (typeof picked !== "string") return;
    try {
      settings = await api.protectFolder(picked);
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
    }
  }

  async function setAsk(ask: boolean) {
    try {
      settings = await api.setForceWithoutAsking(!ask);
    } catch (e) {
      error = api.errorMessage(e);
    }
  }

  let forgotten = $state(false);

  async function setHistory(keep: boolean) {
    try {
      settings = await api.setKeepScanHistory(keep);
      forgotten = false;
      if (!keep && scanState.summary) scanState.summary.changes = null;
    } catch (e) {
      error = api.errorMessage(e);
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
    <h1>Settings</h1>
  </header>

  {#if error}<p class="error">{error}</p>{/if}

  <section class="card block">
    <div class="block-head">
      <div>
        <h2>Protected folders</h2>
        <p class="muted">
          Spacerise never cleans these folders, anything inside them, or any folder that contains them: not with Smart
          Clean, not from the space map, not with the finders. They still appear in scans.
        </p>
      </div>
      <button class="btn primary" onclick={add}><Icon name="plus" size={16} /> Add folder…</button>
    </div>
    {#if settings && settings.protected.length > 0}
      <ul class="list">
        {#each settings.protected as path (path)}
          <li>
            <span class="shield"><Icon name="shield" size={16} /></span>
            <span class="mono path" title={path}>{shortPath(path, ui.home)}</span>
            <button class="btn small ghost" title={revealLabel()} aria-label="{revealLabel()}: {path}" onclick={() => api.revealPath(path)}>
              <Icon name="reveal" size={14} />
            </button>
            <button class="btn small" onclick={() => remove(path)}>Remove</button>
          </li>
        {/each}
      </ul>
    {:else if settings}
      <p class="empty muted">No protected folders yet. Add the ones you care about most, for example a photo archive.</p>
    {/if}
  </section>

  {#if settings}
    <section class="card block">
      <h2>Force clean</h2>
      <label class="toggle">
        <input type="checkbox" checked={!settings.forceWithoutAsking} onchange={(e) => setAsk(e.currentTarget.checked)} />
        <span>
          Ask before forcing skipped items
          <span class="muted">— when off, Force cleans right away if items go to the Trash. Permanent deletion always asks.</span>
        </span>
      </label>
    </section>
  {/if}

  {#if settings}
    <section class="card block">
      <h2>Scan history</h2>
      <label class="toggle">
        <input type="checkbox" checked={settings.keepScanHistory} onchange={(e) => setHistory(e.currentTarget.checked)} />
        <span>
          Show what changed since the previous scan
          <span class="muted">— after each scan, keeps the paths and sizes of the larger folders (nothing about files), on this computer only.</span>
        </span>
      </label>
      {#if settings.keepScanHistory}
        <div class="row-inline">
          <button class="btn small" onclick={forget} disabled={forgotten}>Forget scan history</button>
          {#if forgotten}<span class="muted" role="status">Done. The next scan starts a new history.</span>{/if}
        </div>
      {/if}
    </section>
  {/if}

  <section class="card block">
    <h2>Privacy</h2>
    <p class="muted">
      Spacerise works 100% offline. It has no telemetry, no analytics and no update checks, and it sends nothing to
      any server.
    </p>
  </section>

  {#if settings}
    <section class="card block">
      <h2>Files Spacerise keeps</h2>
      <dl>
        {#if settings.logFile}
          <dt>Clean log</dt>
          <dd class="mono">{shortPath(settings.logFile, ui.home)}</dd>
        {/if}
        {#if settings.settingsFile}
          <dt>Settings</dt>
          <dd class="mono">{shortPath(settings.settingsFile, ui.home)}</dd>
        {/if}
        <dt>Version</dt>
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
