<script lang="ts" module>
  import * as api from "../lib/api";

  // Kept while the app is open: coming back shows the last answer at once, then the new one.
  let items = $state<api.StartupItem[] | null>(null);
</script>

<script lang="ts">
  import { startupReason, t, th, tn, tb } from "../lib/i18n.svelte";
  // Programs that start by themselves: suggestions, an on/off switch per program
  // (reversible, never uninstalls), and "Stop now".
  import Icon from "./Icon.svelte";
  import PageStatus from "./PageStatus.svelte";
  import { formatBytes } from "../lib/format";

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

  const loading = $derived(items === null && !error);
  const suggested = $derived(items?.filter((i) => i.suggestion && i.enabled && i.canChange) ?? []);
  const safeSuggested = $derived(suggested.filter((i) => i.suggestion?.risk === "safe"));
  const toReview = $derived(suggested.length - safeSuggested.length);
  const enabledCount = $derived(items?.filter((i) => i.enabled).length ?? 0);
  // Programs without a suggestion are many on some systems: show them on request.
  const shown = $derived(items ? (showAll ? items : items.filter((i) => i.suggestion || i.running || i.uncertain)) : []);
  const hiddenCount = $derived((items?.length ?? 0) - shown.length);

  function turnedOffText(item: api.StartupItem): string {
    if (item.running) return "{name} will no longer start by itself and was stopped.";
    return item.uncertain
      ? "{name} will no longer start by itself. It was not stopped: if it is running, it may go on until you restart the computer."
      : "{name} will no longer start by itself.";
  }

  async function toggle(item: api.StartupItem, box: HTMLInputElement) {
    if (busy) return;
    busy = item.id;
    message = "";
    error = "";
    try {
      const turningOff = item.enabled;
      await api.setStartupEnabled(item.id, !turningOff, turningOff);
      message = turningOff
        ? t(turnedOffText(item), { name: item.name })
        : t("{name} will start by itself again.", { name: item.name });
      await load();
    } catch (e) {
      const failure = api.errorMessage(e);
      // It may be off and only not stopped: the list knows. The browser has already moved the switch.
      await load();
      box.checked = items?.find((i) => i.id === item.id)?.enabled ?? item.enabled;
      error = failure;
    } finally {
      busy = null;
    }
  }

  async function stopNow(item: api.StartupItem) {
    if (busy) return;
    busy = item.id;
    message = "";
    error = "";
    try {
      await api.stopStartupItem(item.id);
      message = t("{name} was stopped. It may start again next time unless you turn it off.", { name: item.name });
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
    error = "";
    let done = 0;
    let uncertain = 0;
    let failure = "";
    for (const item of safeSuggested) {
      busy = item.id;
      try {
        await api.setStartupEnabled(item.id, false, true);
        done += 1;
        if (item.uncertain) uncertain += 1;
      } catch (e) {
        failure = api.errorMessage(e);
      }
    }
    busy = null;
    if (done > 0) message = tn(done, "{count} program will no longer start by itself.", "{count} programs will no longer start by themselves.", { count: done });
    if (uncertain > 0) {
      message += " " + tn(uncertain, "{count} of them was not stopped and may run until you restart the computer.", "{count} of them were not stopped and may run until you restart the computer.", { count: uncertain });
    }
    await load();
    // Reading the list again clears the message of an earlier error.
    if (failure) error = failure;
  }
</script>

{#if error}<p class="error" role="alert">{tb(error)}</p>{/if}
<PageStatus running={loading || message !== ""} start={loading ? t("Looking for programs that start by themselves…") : message} />
{#if message}<p class="note"><Icon name="check" size={14} /> {message}</p>{/if}

{#if items === null}
  <p class="muted">{t("Looking for programs that start by themselves…")}</p>
{:else if items.length === 0}
  <div class="card empty">
    <span class="empty-icon"><Icon name="check" size={24} /></span>
    <p>{@html th("<strong>Nothing starts by itself</strong> for your user, apart from the system.")}</p>
  </div>
{:else}
  <div class="card summary">
    <div>
      {@html th(enabledCount === 1 ? "<strong>{count} program</strong> starts by itself." : "<strong>{count} programs</strong> start by themselves.", { count: enabledCount })}
      <span class="muted">
        {#if safeSuggested.length > 0}{tn(safeSuggested.length, "{count} is not needed by most people.", "{count} are not needed by most people.", { count: safeSuggested.length })}{/if}
        {#if toReview > 0}{tn(toReview, "{count} is for you to review.", "{count} are for you to review.", { count: toReview })}{/if}
      </span>
    </div>
    {#if safeSuggested.length > 0}
      <button class="btn primary small" onclick={() => (confirmBulk = busy === null)} aria-disabled={busy !== null}>
        {tn(safeSuggested.length, "Turn off {count} suggested program", "Turn off {count} suggested programs", { count: safeSuggested.length })}
      </button>
    {/if}
  </div>

  <ul class="card list">
    {#each shown as item (item.id)}
      <li class:off={!item.enabled}>
        <div class="main">
          <div class="title">
            <span class="name">{item.name}</span>
            <span class="badge neutral">{t(api.STARTUP_KIND_LABELS[item.kind])}</span>
            {#if item.suggestion}
              <span class="badge {item.suggestion.risk}">
                {t(item.suggestion.risk === "safe" ? "Not needed by most" : "Review")}
              </span>
            {/if}
          </div>
          {#if item.suggestion}
            <p class="muted small">{startupReason(item.suggestion.name, item.suggestion.reason)}</p>
          {:else if item.note}
            <p class="muted small"><Icon name="lock" size={12} /> {tb(item.note)}</p>
          {:else}
            <p class="muted small mono command" title={item.command}>{item.command}</p>
          {/if}
        </div>
        <span class="mem">
          {#if item.running}<span class="dot" aria-hidden="true"></span>{formatBytes(item.memory)}{:else if item.uncertain}<span class="muted small" title={t("A program with the same name is running, but it may be another one.")}>{t("May be running")}</span>{:else}<span class="muted small">{t("not running")}</span>{/if}
        </span>
        <span class="actions">
          {#if item.running && item.canChange}
            <button class="btn small ghost" aria-disabled={busy === item.id} aria-label={t("Stop {name} now", { name: item.name })} onclick={() => stopNow(item)}>{t("Stop now")}</button>
          {/if}
          <label class="switch" title={item.canChange ? t("Starts automatically") : tb(item.note ?? "")}>
            <input
              type="checkbox"
              role="switch"
              checked={item.enabled}
              disabled={!item.canChange}
              aria-disabled={busy !== null}
              onclick={(e) => busy && e.preventDefault()}
              onchange={(e) => toggle(item, e.currentTarget)}
              aria-label={t("{name} starts automatically", { name: item.name })}
            />
            <span class="track" aria-hidden="true"><span class="thumb"></span></span>
          </label>
        </span>
      </li>
    {/each}
  </ul>
  {#if hiddenCount > 0 || showAll}
    <button class="btn small ghost more" onclick={() => (showAll = !showAll)}>
      {showAll ? t("Show suggested and running only") : tn(hiddenCount, "Show {count} more program", "Show {count} more programs", { count: hiddenCount })}
    </button>
  {/if}
  <p class="muted small explain">
    <Icon name="shield" size={14} />
    {t("Turning a program off only stops it from starting by itself: nothing is uninstalled, and you can turn it back on here at any time. System components are never changed.")}
  </p>
{/if}

{#if confirmBulk}
  <dialog bind:this={dialog} onclose={() => (confirmBulk = false)} aria-labelledby="bulk-title">
    <div class="sheet">
      <h2 id="bulk-title">{tn(safeSuggested.length, "Turn off {count} program?", "Turn off {count} programs?", { count: safeSuggested.length })}</h2>
      <p class="muted">{t("They will stop now and no longer start by themselves. You can turn each one back on here.")}</p>
      {#if safeSuggested.some((i) => i.uncertain)}
        <p class="muted">{t("Those that may be running are not stopped: they may run until you restart the computer.")}</p>
      {/if}
      <ul class="bulk">
        {#each safeSuggested as item (item.id)}
          <li><strong>{item.name}</strong>{#if item.uncertain}{" "}<span class="muted small">({t("May be running")})</span>{/if} <span class="muted small">— {item.suggestion ? startupReason(item.suggestion.name, item.suggestion.reason) : ""}</span></li>
        {/each}
      </ul>
      <div class="dialog-actions">
        <button class="btn" onclick={() => dialog?.close()}>{t("Cancel")}</button>
        <button class="btn primary" onclick={turnOffSafe}>{t("Turn off")}</button>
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
