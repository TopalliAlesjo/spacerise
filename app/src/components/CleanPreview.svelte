<script lang="ts">
  import { t, th, tn, tb } from "../lib/i18n.svelte";
  // Mandatory preview before any clean: exact items, sizes, what is skipped and why,
  // and an explicit choice between the trash (default) and permanent deletion.
  import Icon from "./Icon.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatCount, shortPath } from "../lib/format";
  import { ui } from "../lib/app.svelte";

  let {
    plan,
    onClose,
    onDone,
  }: {
    plan: api.PlanView;
    onClose: () => void;
    onDone: (report: api.CleanReport) => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let confirmDialog = $state<HTMLDialogElement>();
  /** The plan after "Force" (replaces the one passed in). */
  let forcedPlan = $state<api.PlanView | null>(null);
  const view = $derived(forcedPlan ?? plan);
  let askConfirm = $state(false);
  let dontAskAgain = $state(false);
  let forceWithoutAsking = $state(false);
  let mode = $state<"trash" | "permanent">("trash");
  let typed = $state("");
  let running = $state(false);
  let progress = $state<api.CleanProgress | null>(null);
  let report = $state<api.CleanReport | null>(null);
  let error = $state("");
  let files = $state<Record<number, { files: string[]; truncated: boolean } | "loading">>({});
  let showRefused = $state(false);

  const needsConfirm = $derived(mode === "permanent" || view.permanentBytes > 0);
  /** The word to type for permanent deletion, in the interface language ("DELETE" always works). */
  const confirmWord = $derived(t("DELETE"));
  const confirmed = $derived(["DELETE", confirmWord].includes(typed.trim().toUpperCase()));
  const OUTCOME_LABEL: Record<string, string> = { trashed: "Moved to trash", deleted: "Deleted", skipped: "Skipped", failed: "Failed" };
  const canRun = $derived(view.entries.length > 0 && (mode === "trash" || confirmed));

  $effect(() => {
    dialog?.showModal();
    api
      .getSettings()
      .then((st) => (forceWithoutAsking = st.forceWithoutAsking))
      .catch(() => {});
  });

  $effect(() => {
    if (askConfirm) confirmDialog?.showModal();
  });

  const overridable = $derived(view.refused.filter((r) => r.overridable));
  const hardRefused = $derived(view.refused.filter((r) => !r.overridable));
  /** The question is only skipped when forced items go to the trash (recoverable). */
  const canSkipQuestion = $derived(mode === "trash" && view.permanentBytes === 0);

  function requestForce() {
    if (forceWithoutAsking && canSkipQuestion) forceAndClean();
    else askConfirm = true;
  }

  async function forceAndClean() {
    confirmDialog?.close();
    askConfirm = false;
    if (dontAskAgain && canSkipQuestion) {
      forceWithoutAsking = true;
      api.setForceWithoutAsking(true).catch(() => {});
    }
    error = "";
    try {
      forcedPlan = await api.forcePlan(view.planId);
    } catch (e) {
      error = tb(api.errorMessage(e));
      return;
    }
    // The confirmation above stands in for typing DELETE when deleting permanently.
    await run(mode, mode === "permanent" || (needsConfirm && confirmed));
  }

  async function toggleFiles(entry: api.PlanEntry) {
    if (files[entry.index]) {
      delete files[entry.index];
      return;
    }
    files[entry.index] = "loading";
    try {
      files[entry.index] = await api.planFiles(view.planId, entry.index, 500);
    } catch (e) {
      error = api.errorMessage(e);
      delete files[entry.index];
    }
  }

  async function run(runMode: api.Mode, confirmPermanent = needsConfirm && confirmed) {
    running = true;
    error = "";
    progress = null;
    try {
      report = await api.executeClean(view.planId, runMode, confirmPermanent, (p) => (progress = p));
      if (runMode !== "dryRun") onDone(report);
    } catch (e) {
      error = api.errorMessage(e);
    } finally {
      running = false;
    }
  }

  function close() {
    dialog?.close();
    onClose();
  }

  function label(entry: { label: string; action: api.Action } | api.EntryResult): string {
    return tb(shortPath(entry.label, ui.home));
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="preview-title">
  <div class="sheet">
    {#if report}
      <h2 id="preview-title">{t(report.mode === "dryRun" ? "Dry run finished" : "Done")}</h2>
      {#if report.mode === "dryRun"}
        <p>{@html th("Nothing was changed. Cleaning would free <strong>{size}</strong>.", { size: formatBytes(view.totalBytes) })}</p>
      {:else}
        <p class="big">{t("{size} freed", { size: formatBytes(report.freedBytes) })}</p>
        <p class="muted">
          {t("{cleaned} cleaned · {skipped} skipped · {failed} failed", { cleaned: report.cleaned, skipped: report.skipped, failed: report.failed })}
          {#if report.mode === "trash" && report.cleaned > 0}· {t("items are in the trash and can be restored")}{/if}
        </p>
      {/if}
      {@const problems = report.results.filter((r) => r.outcome.status === "failed" || (r.outcome.status === "skipped" && report?.mode !== "dryRun"))}
      {#if problems.length > 0}
        <ul class="list">
          {#each problems as r (r.label)}
            <li>
              <div class="row">
                <span class="mono path">{label(r)}</span>
                <span class="badge {r.outcome.status === 'failed' ? 'caution' : 'review'}">{t(OUTCOME_LABEL[r.outcome.status])}</span>
              </div>
              <span class="muted small">{tb(r.outcome.status === "failed" ? r.outcome.error : r.outcome.status === "skipped" ? r.outcome.reason : "")}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="actions">
        {#if report.mode === "dryRun"}
          <button class="btn" onclick={() => (report = null)}>{t("Back to review")}</button>
        {/if}
        <button class="btn primary" onclick={close}>{t("Close")}</button>
      </div>
    {:else}
      <h2 id="preview-title">{t("Review before cleaning")}</h2>
      <p class="muted">
        {@html th("{count} items · <strong>{size}</strong>. Check the list: only these exact paths will be touched.", { count: formatCount(view.entries.length), size: formatBytes(view.totalBytes) })}
      </p>

      <ul class="list entries">
        {#each view.entries as entry (entry.index)}
          <li>
            <div class="row">
              <span class="mono path" title={entry.label}>{label(entry)}</span>
              {#if entry.forced}<span class="badge caution">{t("forced")}</span>{/if}
              {#if entry.permanent}<span class="badge caution">{t("permanent")}</span>{/if}
              <span class="size">{formatBytes(entry.size)}</span>
              {#if entry.action.type === "delete"}
                <button class="btn small ghost" onclick={() => toggleFiles(entry)} aria-expanded={!!files[entry.index]}>
                  {files[entry.index] ? t("Hide files") : t("Show files")}
                </button>
              {/if}
            </div>
            {#if files[entry.index] === "loading"}
              <p class="muted small">{t("Listing files…")}</p>
            {:else if files[entry.index]}
              {@const listing = files[entry.index] as { files: string[]; truncated: boolean }}
              <ul class="files mono">
                {#each listing.files as file (file)}<li>{shortPath(file, ui.home)}</li>{/each}
                {#if listing.truncated}<li class="muted">… {t("more files not shown")}</li>{/if}
              </ul>
            {/if}
          </li>
        {:else}
          <li class="muted">{t("Nothing can be cleaned.")}</li>
        {/each}
      </ul>

      {#if view.refused.length > 0}
        <button class="btn small ghost refused-toggle" onclick={() => (showRefused = !showRefused)} aria-expanded={showRefused}>
          <Icon name="shield" size={14} />
          {tn(view.refused.length, "{count} item will be skipped for safety", "{count} items will be skipped for safety", { count: view.refused.length })}
        </button>
        {#if showRefused}
          <ul class="list">
            {#each view.refused as r (r.label)}
              <li>
                <div class="row">
                  {#if !r.overridable}<span class="lock" title={t("Always protected")}><Icon name="lock" size={13} /></span>{/if}
                  <span class="mono path">{shortPath(r.label, ui.home)}</span>
                </div>
                <span class="muted small">{tb(r.message)}</span>
              </li>
            {/each}
          </ul>
          {#if hardRefused.length > 0}
            <p class="muted small">
              <Icon name="lock" size={12} /> {t("System folders, other users' files, key folders, passwords and keys, and folders you protected in Settings are never cleaned, even with Force.")}
            </p>
          {/if}
        {/if}
        {#if overridable.length > 0}
          <div class="force">
            <span>
              {@html th(overridable.length === 1 ? "<strong>{count} skipped item</strong> can be cleaned anyway" : "<strong>{count} skipped items</strong> can be cleaned anyway", { count: overridable.length })}
              <span class="muted">{t("(git work, app data, changed or cloud-only files)")}</span>
            </span>
            <button class="btn danger small" onclick={requestForce} disabled={running}>
              <Icon name="alert" size={14} /> {t("Force clean")}
            </button>
          </div>
        {/if}
      {/if}

      <fieldset>
        <legend class="sr-only">{t("How to clean")}</legend>
        <label class="choice">
          <input type="radio" name="mode" value="trash" bind:group={mode} />
          <span><strong>{t("Move to Trash")}</strong> <span class="muted">— {t("recommended, you can restore items")}</span></span>
        </label>
        <label class="choice">
          <input type="radio" name="mode" value="permanent" bind:group={mode} />
          <span><strong>{t("Delete permanently")}</strong> <span class="muted">— {t("frees space now, cannot be undone")}</span></span>
        </label>
      </fieldset>

      {#if view.permanentBytes > 0}
        <p class="warn"><Icon name="alert" size={14} /> {t("{size} are permanent actions (Docker, emptying the trash) and never go to the trash.", { size: formatBytes(view.permanentBytes) })}{mode === "trash" ? " " + t("They are skipped unless you type {word} below.", { word: confirmWord }) : ""}</p>
      {/if}
      {#if needsConfirm}
        <label class="confirm">
          {@html th("Type <strong>{word}</strong> to allow permanent deletion", { word: confirmWord })}
          <input type="text" bind:value={typed} autocomplete="off" spellcheck="false" />
        </label>
      {/if}

      {#if running}
        <div class="progress">
          <div class="track"><div class="fill" style:width="{progress ? (progress.done / Math.max(1, progress.total)) * 100 : 0}%"></div></div>
          <span class="muted small mono">{progress?.current ? shortPath(progress.current, ui.home) : t("Starting…")}</span>
        </div>
      {/if}
      {#if error}<p class="error">{tb(error)}</p>{/if}

      <div class="actions">
        {#if running}
          <button class="btn" onclick={() => api.cancelOperation()}>{t("Stop")}</button>
        {/if}
        <button class="btn" onclick={close} disabled={running}>{t("Cancel")}</button>
        <button class="btn" onclick={() => run("dryRun")} disabled={running || view.entries.length === 0}>{t("Dry run")}</button>
        <button
          class="btn {mode === 'permanent' ? 'danger' : 'primary'}"
          onclick={() => run(mode)}
          disabled={running || !canRun}
        >
          <Icon name="trash" size={16} />
          {mode === "permanent" ? t("Delete permanently") : t("Move to Trash")}
        </button>
      </div>
    {/if}
  </div>
</dialog>

{#if askConfirm}
  <dialog class="confirm-dialog" bind:this={confirmDialog} onclose={() => (askConfirm = false)} aria-labelledby="force-title">
    <div class="sheet">
      <h2 id="force-title">{tn(overridable.length, "Force clean {count} skipped item?", "Force clean {count} skipped items?", { count: overridable.length })}</h2>
      <p class="muted">
        {t("Spacerise skipped them on purpose: they may be work in a git repository, app data, files that changed after the review, or files stored in the cloud.")}
        {#if mode === "permanent"}
          <strong class="danger-text">{t("Everything in this review will be deleted permanently, with no way to restore it.")}</strong>
        {:else}
          {t("Everything in this review will be moved to the Trash, so you can still restore it.")}
        {/if}
      </p>
      {#if canSkipQuestion}
        <label class="dont-ask"><input type="checkbox" bind:checked={dontAskAgain} /> {t("Don't ask me again")}</label>
      {/if}
      <div class="actions">
        <button class="btn" onclick={() => confirmDialog?.close()}>{t("Cancel")}</button>
        <button class="btn danger" onclick={forceAndClean}>
          <Icon name="trash" size={16} />
          {mode === "permanent" ? t("Force and delete permanently") : t("Force and move to Trash")}
        </button>
      </div>
    </div>
  </dialog>
{/if}

<style>
  dialog {
    width: min(760px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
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
    max-height: calc(100vh - 50px);
    overflow-y: auto;
  }

  p {
    margin: 0;
  }

  .big {
    font-size: 28px;
    font-weight: 700;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 10px;
    max-height: 300px;
    overflow-y: auto;
  }

  .list > li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 8px;
    border-radius: 6px;
  }

  .list > li:hover {
    background: var(--surface-2);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .size {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .files {
    list-style: none;
    margin: 0 0 0 12px;
    padding: 0;
    max-height: 160px;
    overflow-y: auto;
    color: var(--text-muted);
    user-select: text;
  }

  .small {
    font-size: 12px;
  }

  .refused-toggle {
    align-self: flex-start;
    color: var(--text-muted);
  }

  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }

  .choice {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .warn {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--review-soft);
    color: var(--review);
    font-size: 13px;
  }

  .confirm {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }

  .confirm input {
    width: 140px;
    font-family: ui-monospace, monospace;
  }

  .progress {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .track {
    height: 6px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s ease;
  }

  .error {
    color: var(--danger);
  }

  .force {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent);
    border-radius: 10px;
    background: var(--danger-soft);
    font-size: 13px;
  }

  .lock {
    display: grid;
    color: var(--text-muted);
  }

  .confirm-dialog {
    width: min(480px, calc(100vw - 48px));
  }

  .dont-ask {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .danger-text {
    color: var(--danger);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
</style>
