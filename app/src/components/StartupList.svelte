<script lang="ts">
  // Programs that start by themselves: suggestions, an on/off switch per program
  // (reversible, never uninstalls), and "Stop now".
  import Icon from "./Icon.svelte";
  import * as api from "../lib/api";
  import { formatBytes } from "../lib/format";

  let items = $state<api.StartupItem[] | null>(null);
  let error = $state("");
  let message = $state("");
  let busy = $state<string | null>(null);
  let confirmBulk = $state(false);
  let dialog = $state<HTMLDialogElement>();
  let showAll = $state(false);

  async function load() {
    try {
      items = await api.startupItems();
      error = "";
    } catch (e) {
      error = api.errorMessage(e);
    }
  }

  $effect(() => {
    load();
  });

  $effect(() => {
    if (confirmBulk) dialog?.showModal();
  });

  const suggested = $derived(items?.filter((i) => i.suggestion && i.enabled && i.canChange) ?? []);
  const safeSuggested = $derived(suggested.filter((i) => i.suggestion?.risk === "safe"));
  const enabledCount = $derived(items?.filter((i) => i.enabled).length ?? 0);
  // Programs without a suggestion are many on some systems: show them on request.
  const shown = $derived(items ? (showAll ? items : items.filter((i) => i.suggestion || i.running)) : []);
  const hiddenCount = $derived((items?.length ?? 0) - shown.length);

  async function toggle(item: api.StartupItem) {
    busy = item.id;
    message = "";
    try {
      const turningOff = item.enabled;
      await api.setStartupEnabled(item.id, !turningOff, turningOff);
      message = turningOff
        ? `${item.name} will no longer start by itself${item.running ? " and was stopped" : ""}.`
        : `${item.name} will start by itself again.`;
      await load();
    } catch (e) {
      error = api.errorMessage(e);
    } finally {
      busy = null;
    }
  }

  async function stopNow(item: api.StartupItem) {
    busy = item.id;
    message = "";
    try {
      await api.stopStartupItem(item.id);
      message = `${item.name} was stopped. It may start again next time unless you turn it off.`;
      setTimeout(load, 1000);
    } catch (e) {
      error = api.errorMessage(e);
    } finally {
      busy = null;
    }
  }

  async function turnOffSafe() {
    dialog?.close();
    confirmBulk = false;
    message = "";
    let done = 0;
    for (const item of safeSuggested) {
      busy = item.id;
      try {
        await api.setStartupEnabled(item.id, false, true);
        done += 1;
      } catch (e) {
        error = api.errorMessage(e);
      }
    }
    busy = null;
    message = `${done} program${done === 1 ? "" : "s"} will no longer start by themselves.`;
    await load();
  }
</script>

{#if error}<p class="error">{error}</p>{/if}
{#if message}<p class="note" role="status"><Icon name="check" size={14} /> {message}</p>{/if}

{#if items === null}
  <p class="muted">Looking for programs that start by themselves…</p>
{:else if items.length === 0}
  <div class="card empty">
    <span class="empty-icon"><Icon name="check" size={24} /></span>
    <p><strong>Nothing starts by itself</strong> for your user, apart from the system.</p>
  </div>
{:else}
  <div class="card summary">
    <div>
      <strong>{enabledCount} program{enabledCount === 1 ? "" : "s"}</strong> start by themselves.
      {#if suggested.length > 0}
        <span class="muted">{suggested.length} of them are usually not needed all the time.</span>
      {/if}
    </div>
    {#if safeSuggested.length > 0}
      <button class="btn primary small" onclick={() => (confirmBulk = true)} disabled={busy !== null}>
        Turn off {safeSuggested.length} suggested
      </button>
    {/if}
  </div>

  <ul class="card list">
    {#each shown as item (item.id)}
      <li class:off={!item.enabled}>
        <div class="main">
          <div class="title">
            <span class="name">{item.name}</span>
            <span class="badge neutral">{api.STARTUP_KIND_LABELS[item.kind]}</span>
            {#if item.suggestion}
              <span class="badge {item.suggestion.risk}">
                {item.suggestion.risk === "safe" ? "Not needed by most" : "Review"}
              </span>
            {/if}
          </div>
          {#if item.suggestion}
            <p class="muted small">{item.suggestion.reason}</p>
          {:else if item.note}
            <p class="muted small"><Icon name="lock" size={12} /> {item.note}</p>
          {:else}
            <p class="muted small mono command" title={item.command}>{item.command}</p>
          {/if}
        </div>
        <span class="mem">
          {#if item.running}<span class="dot" aria-hidden="true"></span>{formatBytes(item.memory)}{:else}<span class="muted small">not running</span>{/if}
        </span>
        <span class="actions">
          {#if item.running && item.canChange}
            <button class="btn small ghost" disabled={busy === item.id} onclick={() => stopNow(item)}>Stop now</button>
          {/if}
          <label class="switch" title={item.canChange ? "Starts automatically" : (item.note ?? "")}>
            <input
              type="checkbox"
              role="switch"
              checked={item.enabled}
              disabled={!item.canChange || busy !== null}
              onchange={() => toggle(item)}
              aria-label="{item.name} starts automatically"
            />
            <span class="track" aria-hidden="true"><span class="thumb"></span></span>
          </label>
        </span>
      </li>
    {/each}
  </ul>
  {#if hiddenCount > 0 || showAll}
    <button class="btn small ghost more" onclick={() => (showAll = !showAll)}>
      {showAll ? "Show suggested and running only" : `Show ${hiddenCount} more`}
    </button>
  {/if}
  <p class="muted small explain">
    <Icon name="shield" size={14} />
    Turning a program off only stops it from starting by itself: nothing is uninstalled, and you can turn it back on
    here at any time. System components are never changed.
  </p>
{/if}

{#if confirmBulk}
  <dialog bind:this={dialog} onclose={() => (confirmBulk = false)} aria-labelledby="bulk-title">
    <div class="sheet">
      <h2 id="bulk-title">Turn off {safeSuggested.length} program{safeSuggested.length === 1 ? "" : "s"}?</h2>
      <p class="muted">They will stop now and no longer start by themselves. You can turn each one back on here.</p>
      <ul class="bulk">
        {#each safeSuggested as item (item.id)}
          <li><strong>{item.name}</strong> <span class="muted small">— {item.suggestion?.reason}</span></li>
        {/each}
      </ul>
      <div class="dialog-actions">
        <button class="btn" onclick={() => dialog?.close()}>Cancel</button>
        <button class="btn primary" onclick={turnOffSafe}>Turn off</button>
      </div>
    </div>
  </dialog>
{/if}

<style>
  .summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 4px 0;
  }

  .list li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 96px auto;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
  }

  .list li + li {
    border-top: 1px solid var(--border);
  }

  .list li.off .name {
    color: var(--text-muted);
  }

  .main {
    min-width: 0;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .name {
    font-weight: 600;
  }

  .main p {
    margin: 3px 0 0;
  }

  .command {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mem {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--safe);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .switch {
    position: relative;
    display: inline-flex;
    cursor: pointer;
  }

  .switch input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: inherit;
  }

  .track {
    width: 36px;
    height: 20px;
    border-radius: 999px;
    background: var(--border-strong);
    transition: background-color 0.15s ease;
  }

  .thumb {
    display: block;
    width: 16px;
    height: 16px;
    margin: 2px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgb(0 0 0 / 30%);
    transition: transform 0.15s ease;
  }

  .switch input:checked + .track {
    background: var(--accent);
  }

  .switch input:checked + .track .thumb {
    transform: translateX(16px);
  }

  .switch input:focus-visible + .track {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .switch input:disabled + .track {
    opacity: 0.45;
  }

  .switch:has(input:disabled) {
    cursor: not-allowed;
  }

  .small {
    font-size: 12px;
  }

  .more {
    align-self: flex-start;
  }

  .explain {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 0;
  }

  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--safe);
    font-size: 13px;
  }

  .error {
    color: var(--danger);
  }

  .empty {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 18px;
  }

  .empty p {
    margin: 0;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 12px;
    background: var(--safe-soft);
    color: var(--safe);
  }

  dialog {
    width: min(520px, calc(100vw - 48px));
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

  .bulk {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 240px;
    overflow-y: auto;
  }

  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  @media (prefers-reduced-motion: reduce) {
    .track,
    .thumb {
      transition: none;
    }
  }
</style>
