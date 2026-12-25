<script lang="ts">
  import { t, th, tn, tb } from "../lib/i18n.svelte";
  // Mandatory preview before any clean: exact items, sizes, what is skipped and why,
  // and an explicit choice between the trash (default) and permanent deletion.
  import { untrack } from "svelte";
  import FreeNow from "./FreeNow.svelte";
  import Icon from "./Icon.svelte";
  import RestoreResult from "./RestoreResult.svelte";
  import VerifyList from "./VerifyList.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatCount, shortPath } from "../lib/format";
  import { notice, openTrash, preview, purges, restores, ui, undoClean } from "../lib/app.svelte";
  import { tasks, whileChanging } from "../lib/tasks.svelte";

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
  let heading = $state<HTMLHeadingElement>();
  let cancelForce = $state<HTMLButtonElement>();
  let confirmDialog = $state<HTMLDialogElement>();
  /** The plan after "Clean anyway" (replaces the one passed in). */
  let forcedPlan = $state<api.PlanView | null>(null);
  const view = $derived(forcedPlan ?? plan);
  /** Uninstalling an app: neither permanent deletion nor "Clean anyway". */
  const trashOnly = $derived(view.trashOnly);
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
  /** Open from the start when nothing can be cleaned: the reasons are what matters then. */
  let showRefused = $state(untrack(() => plan.entries.length === 0));
  let showVerify = $state(untrack(() => plan.entries.length === 0));

  /** Asked of the entries: a trash of empty folders takes no space, but emptying it is permanent. */
  const hasPermanent = $derived(view.entries.some((e) => e.permanent));
  const needsConfirm = $derived(mode === "permanent" || hasPermanent);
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

  // Start (and restart, when the report replaces the review) from the top: no button is one
  // stray Enter away, and screen readers begin with the title.
  $effect(() => {
    void report;
    heading?.focus();
  });

  $effect(() => {
    if (!askConfirm) return;
    confirmDialog?.showModal();
    cancelForce?.focus();
  });

  const skipped = $derived(view.refused.filter((r) => !r.verify));
  const overridable = $derived(trashOnly ? [] : skipped.filter((r) => r.overridable));
  const hardRefused = $derived(trashOnly ? [] : skipped.filter((r) => !r.overridable));
  /** Nothing to clean, and nothing "Clean anyway" could add: only the reasons and a way out are shown. */
  const onlyReasons = $derived(view.entries.length === 0 && overridable.length === 0);
  /** Refused because they are, or contain, DLL files: listed apart, never forceable. */
  const toVerify = $derived(view.refused.flatMap((r) => (r.verify ? [{ path: r.path ?? r.label, ...r.verify }] : [])));
  const verifyCount = $derived(toVerify.reduce((sum, r) => sum + r.count, 0));

  /** What the clean did, by outcome: only deleted items have freed space already. */
  function outcomeTotal(status: "trashed" | "deleted") {
    const done = (report?.results ?? []).filter((r) => r.outcome.status === status);
    return { count: done.length, size: done.reduce((sum, r) => sum + r.size, 0) };
  }
  const trashed = $derived(outcomeTotal("trashed"));
  const deleted = $derived(outcomeTotal("deleted"));
  const restore = $derived(report?.id ? restores[report.id] : undefined);
  const purge = $derived(report?.id ? purges[report.id] : undefined);
  /** Being deleted for good, or already gone: nothing is left to put back. */
  const purged = $derived(!!purge?.running || !!purge?.report);
  const allFreed = $derived(!!purge?.report?.deleted && purge.report.problems.length === 0);
  /** Offered after a move to the trash, and again for items that could still come back. */
  const canUndo = $derived(
    !!report?.id && trashed.count > 0 && !purged && !restore?.running && (!restore?.report || restore.report.results.some((r) => r.status === "occupied" || r.status === "failed")),
  );
  const undone = $derived((restore?.report?.restored ?? 0) > 0);

  const problems = $derived(
    (report?.results ?? []).filter((r) => r.outcome.status === "failed" || (r.outcome.status === "skipped" && report?.mode !== "dryRun")),
  );
  const app = $derived(preview.app);
  /** The app itself went to the trash: say so, rather than how much moved. */
  const uninstalled = $derived(!!app?.path && !!report?.results.some((r) => r.path === app.path && r.outcome.status === "trashed"));

  const allBack = $derived(undone && restore?.report?.results.every((r) => r.status === "restored"));

  async function undo() {
    if (!report?.id) return;
    // The button goes away: keep the focus inside the dialog.
    heading?.focus();
    await undoClean(report.id);
  }

  /** Freed for good, including what a deletion removed before it had to stop. */
  const freed = $derived(deleted.size + (report?.results ?? []).reduce((sum, r) => sum + r.partlyFreed, 0));
  /** The question is only skipped when forced items go to the trash (recoverable). */
  const canSkipQuestion = $derived(mode === "trash" && !hasPermanent);

  function requestForce() {
    if (forceWithoutAsking && canSkipQuestion) forceAndClean();
    else askConfirm = true;
  }

  /** The engine has nothing to stop while the forced items are checked: they are not cleaned then. */
  let stopped = false;
  function stop() {
    stopped = true;
    api.cancelOperation();
  }

  async function forceAndClean() {
    confirmDialog?.close();
    askConfirm = false;
    if (dontAskAgain && canSkipQuestion) {
      forceWithoutAsking = true;
      api.setForceWithoutAsking(true).catch(() => {});
    }
    error = "";
    running = true;
    stopped = false;
    try {
      forcedPlan = await api.forcePlan(view.planId);
      // The entries have new numbers.
      files = {};
    } catch (e) {
      error = api.errorMessage(e);
      running = false;
      return;
    }
    if (stopped) {
      running = false;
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
    const { planId } = view;
    try {
      const found = await api.planFiles(planId, entry.index, 500);
      if (planId === view.planId) files[entry.index] = found;
    } catch (e) {
      if (planId !== view.planId) return;
      error = api.errorMessage(e);
      delete files[entry.index];
    }
  }

  async function run(runMode: api.Mode, confirmPermanent = needsConfirm && confirmed) {
    running = true;
    error = "";
    progress = null;
    try {
      report = await whileChanging("clean", () => api.executeClean(view.planId, runMode, confirmPermanent, (p) => (progress = p)));
      if (runMode !== "dryRun") onDone(report);
    } catch (e) {
      error = api.errorMessage(e);
    } finally {
      running = false;
    }
  }

  /** Escape must not hide a clean that is still going on. */
  function onWindowKeydown(e: KeyboardEvent) {
    if (running && e.key === "Escape") e.preventDefault();
  }

  function onCancel(e: Event) {
    if (running) e.preventDefault();
  }

  /** The browser lets a repeated Escape skip `cancel`: open the dialog again in that case. */
  function onClosed() {
    if (running) dialog?.showModal();
    else onClose();
  }

  function label(entry: { label: string; action: api.Action } | api.EntryResult): string {
    return tb(shortPath(entry.label, ui.home));
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<dialog bind:this={dialog} oncancel={onCancel} onclose={onClosed} aria-labelledby="preview-title">
  <div class="sheet">
    <h2 id="preview-title" tabindex="-1" bind:this={heading}>
      {!report ? (trashOnly ? t("Review before uninstalling") : t("Review before cleaning")) : report.mode === "dryRun" ? t("Dry run finished") : t("Done")}
    </h2>
    {#if report}
      <div class="body">
      {#if report.mode === "dryRun"}
        <p>
          {t("Nothing was changed.")}
          {#if mode === "permanent"}
            {@html th("Cleaning would delete <strong>{size}</strong> permanently and free that space.", { size: formatBytes(view.totalBytes) })}
          {:else}
            {#if view.trashBytes > 0 || !hasPermanent}
              {@html th("Cleaning would move <strong>{size}</strong> to the Trash.", { size: formatBytes(view.trashBytes) })}
            {/if}
            {#if hasPermanent}
              {@html th(confirmed ? "<strong>{size}</strong> would be deleted permanently." : "<strong>{size}</strong> of permanent actions would be skipped.", { size: formatBytes(view.permanentBytes) })}
            {/if}
          {/if}
        </p>
      {:else}
        <p class="big">
          {#if undone}
            {t(allBack ? "Everything is back" : "Partly undone")}
          {:else if report.cleaned === 0 && freed === 0}
            {t("Nothing was cleaned")}
          {:else if uninstalled && app}
            {t("{name} uninstalled", { name: app.name })}
          {:else if allFreed && purge?.report}
            {t("{size} freed", { size: formatBytes(freed + purge.report.bytes) })}
          {:else if trashed.count > 0}
            {t("{size} moved to the Trash", { size: formatBytes(trashed.size) })}
          {:else}
            {t("{size} freed", { size: formatBytes(freed) })}
          {/if}
        </p>
        {#if restore}<RestoreResult {restore} />{/if}
        {#if trashed.count > 0 && !undone}
          {#if uninstalled}<p>{t("{size} moved to the Trash", { size: formatBytes(trashed.size) })}.</p>{/if}
          {#if allFreed}
            <p>{t("The space is free now.")}</p>
          {:else if report.id}
            <FreeNow id={report.id} count={trashed.count} size={trashed.size} />
          {:else}
            <p>{t("The space is freed when you empty the Trash. Until then you can restore the items.")}</p>
          {/if}
          {#if freed > 0 && !allFreed}
            <p>{t("Another {size} was deleted permanently, so that space is already free.", { size: formatBytes(freed) })}</p>
          {/if}
        {/if}
        <p class="muted" hidden={undone}>
          {tn(report.cleaned, "{count} item cleaned", "{count} items cleaned", { count: formatCount(report.cleaned) })}
          {#if report.skipped > 0}· {tn(report.skipped, "{count} skipped", "{count} items skipped", { count: formatCount(report.skipped) })}{/if}
          {#if report.failed > 0}· {tn(report.failed, "{count} failed", "{count} items failed", { count: formatCount(report.failed) })}{/if}
        </p>
      {/if}
      {#if problems.length > 0}
        <ul class="list">
          {#each problems as r, i (i)}
            <li>
              <div class="row">
                <span class="mono path">{label(r)}</span>
                <span class="badge {r.outcome.status === 'failed' ? 'caution' : 'review'}">{r.partlyFreed > 0 ? t("Partly removed") : t(OUTCOME_LABEL[r.outcome.status])}</span>
              </div>
              <span class="muted small">{tb(r.outcome.status === "failed" ? r.outcome.error : r.outcome.status === "skipped" ? r.outcome.reason : "")}</span>
            </li>
          {/each}
        </ul>
      {/if}
      </div>
      {#if notice.error}<p class="error" role="alert">{tb(notice.error)}</p>{/if}
      <div class="actions">
        {#if report.mode === "dryRun"}
          <button class="btn" onclick={() => (report = null)}>{t("Back to review")}</button>
        {/if}
        {#if canUndo}
          <button class="btn" onclick={undo}><Icon name="undo" size={16} /> {restore ? t("Try again") : t("Undo clean")}</button>
        {/if}
        {#if report.mode !== "dryRun" && trashed.count > 0 && (!purged || !!purge?.report?.problems.length)}
          <button class="btn" onclick={openTrash}><Icon name="trash" size={16} /> {t("Open Trash")}</button>
        {/if}
        <button class="btn primary" onclick={() => dialog?.close()}>{t("Close")}</button>
      </div>
    {:else}
      <div class="body">
      {#if view.entries.length > 0}
        <p class="muted">
          {@html th(view.entries.length === 1 ? "{count} item · <strong>{size}</strong>. Check the list: only this exact path will be touched." : "{count} items · <strong>{size}</strong>. Check the list: only these exact paths will be touched.", { count: formatCount(view.entries.length), size: formatBytes(view.totalBytes) })}
        </p>
      {/if}

      <ul class="list">
        {#each view.entries as entry (entry.index)}
          <li>
            <div class="row">
              <span class="mono path" title={entry.action.type === "delete" ? entry.label : tb(entry.label)}>{label(entry)}</span>
              {#if entry.forced}<span class="badge caution">{t("cleaned anyway")}</span>{/if}
              {#if entry.permanent}<span class="badge caution">{t("permanent")}</span>{/if}
              <span class="size">{formatBytes(entry.size)}</span>
              {#if entry.action.type === "delete"}
                <button class="btn small ghost" aria-label="{files[entry.index] ? t('Hide files') : t('Show files')}: {entry.label}" onclick={() => toggleFiles(entry)} aria-expanded={!!files[entry.index]}>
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

      {#if skipped.length > 0}
        <button class="btn small ghost toggle" onclick={() => (showRefused = !showRefused)} aria-expanded={showRefused}>
          <Icon name="shield" size={14} />
          {tn(skipped.length, "{count} item will be skipped for safety", "{count} items will be skipped for safety", { count: formatCount(skipped.length) })}
        </button>
        {#if showRefused}
          <ul class="list">
            {#each skipped as r, i (i)}
              <li>
                <div class="row">
                  {#if !r.overridable}<span class="lock" title={t("Always protected")}><Icon name="lock" size={13} /></span>{/if}
                  <span class="mono path" title={r.path ? r.label : tb(r.label)}>{shortPath(r.path ? r.label : tb(r.label), ui.home)}</span>
                </div>
                <span class="muted small">{tb(r.message)}</span>
              </li>
            {/each}
          </ul>
          {#if hardRefused.length > 0}
            <p class="muted small protected">
              <Icon name="lock" size={12} />
              {t("System folders, other users' files, key folders, passwords and keys, DLL files, and folders you protected in Settings are never cleaned, not even with Clean anyway.")}
            </p>
          {/if}
          {#if overridable.length > 0}
            <div class="force">
              <span>
                {@html th(overridable.length === 1 ? "<strong>{count} skipped item</strong> can be cleaned anyway" : "<strong>{count} skipped items</strong> can be cleaned anyway", { count: overridable.length })}
                <span class="muted">{t("(git work, app data, changed or cloud-only files)")}</span>
              </span>
              <button class="btn small" onclick={requestForce} disabled={running}>{t("Clean anyway")}</button>
            </div>
          {/if}
        {/if}
      {/if}

      {#if toVerify.length > 0}
        <button class="btn small ghost toggle" onclick={() => (showVerify = !showVerify)} aria-expanded={showVerify}>
          <Icon name="lock" size={14} />
          {tn(verifyCount, "{count} DLL file to verify: not cleaned", "{count} DLL files to verify: not cleaned", { count: formatCount(verifyCount) })}
        </button>
        {#if showVerify}<div class="verify"><VerifyList entries={toVerify} /></div>{/if}
      {/if}

      </div>

      <div class="footer">
      {#if trashOnly && !onlyReasons}
        <p class="muted small">{t("Everything goes to the Trash, so you can put it back.")}</p>
      {:else if !onlyReasons}
        <fieldset disabled={running}>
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
      {/if}

      {#if hasPermanent}
        <p class="warn"><Icon name="alert" size={14} /> {t("{size} are permanent actions (Docker, emptying the trash) and never go to the trash.", { size: formatBytes(view.permanentBytes) })}{mode === "trash" ? " " + t("They are skipped unless you type {word} below.", { word: confirmWord }) : ""}</p>
      {/if}
      {#if needsConfirm}
        <label class="confirm">
          {@html th("Type <strong>{word}</strong> to allow permanent deletion", { word: confirmWord })}
          <input type="text" bind:value={typed} autocomplete="off" spellcheck="false" />
        </label>
      {/if}

        {#if tasks.running}
          <p class="warn"><Icon name="alert" size={14} /> {tasks.running === "scan" ? t("A scan is running. Going on here stops it.") : t("A search is running. Going on here stops it.")}</p>
        {/if}
        {#if running}
          <div class="progress">
            <div class="track"><div class="fill" style:width="{progress ? (progress.done / Math.max(1, progress.total)) * 100 : 0}%"></div></div>
            <span class="muted small mono">{progress?.current ? tb(shortPath(progress.current, ui.home)) : t("Starting…")}</span>
          </div>
        {/if}
        {#if error || notice.error}<p class="error" role="alert">{tb(error || notice.error)}</p>{/if}

        <div class="actions">
          {#if !onlyReasons && view.entries.length > 0}
            <button class="quiet" onclick={() => run("dryRun")} disabled={running}>{t("Try it without changing anything")}</button>
          {/if}
          {#if running}
            <button class="btn" onclick={stop}>{t("Stop")}</button>
          {/if}
          <button class="btn" onclick={() => dialog?.close()} disabled={running}>{onlyReasons ? t("Close") : t("Cancel")}</button>
          {#if !onlyReasons}
            <button
              class="btn {mode === 'permanent' ? 'danger' : 'primary'}"
              onclick={() => run(mode)}
              disabled={running || !canRun}
            >
              <Icon name="trash" size={16} />
              {mode === "permanent" ? t("Delete permanently") : t("Move to Trash")}
            </button>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</dialog>

{#if askConfirm}
  <dialog class="confirm-dialog" bind:this={confirmDialog} onclose={() => (askConfirm = false)} aria-labelledby="force-title">
    <div class="sheet">
      <h2 id="force-title">{tn(overridable.length, "Clean {count} skipped item anyway?", "Clean {count} skipped items anyway?", { count: overridable.length })}</h2>
      <p class="muted">
        {tn(
          overridable.length,
          "Spacerise skipped it on purpose: it may be work in a git repository, app data, a file that changed after the review, or a file stored in the cloud.",
          "Spacerise skipped them on purpose: they may be work in a git repository, app data, files that changed after the review, or files stored in the cloud.",
        )}
        {#if mode === "permanent"}
          <strong class="danger-text">{t("Everything in this review will be deleted permanently, with no way to restore it.")}</strong>
        {:else if !hasPermanent}
          {t("Everything in this review will be moved to the Trash, so you can still restore it.")}
        {:else}
          {#if confirmed}
            <strong class="danger-text">{t("{size} are permanent actions (Docker, emptying the trash): they cannot be undone.", { size: formatBytes(view.permanentBytes) })}</strong>
          {:else}
            {@html th("<strong>{size}</strong> of permanent actions would be skipped.", { size: formatBytes(view.permanentBytes) })}
          {/if}
          {t("Everything else in this review will be moved to the Trash, so you can still restore it.")}
        {/if}
      </p>
      {#if canSkipQuestion}
        <label class="dont-ask"><input type="checkbox" bind:checked={dontAskAgain} /> {t("Don't ask me again")}</label>
      {/if}
      <div class="actions">
        <button class="btn" bind:this={cancelForce} onclick={() => confirmDialog?.close()}>{t("Cancel")}</button>
        <button class="btn danger" onclick={forceAndClean}>
          <Icon name="trash" size={16} />
          {mode === "permanent" ? t("Delete permanently anyway") : needsConfirm && confirmed ? t("Clean anyway") : t("Move to Trash anyway")}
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
    overflow: hidden;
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
    /* Only for a window too low even for the choices below the list. */
    overflow-y: auto;
  }

  /* The one part that scrolls: title, choices and buttons stay in sight. */
  .body {
    flex: 0 1 auto;
    min-height: min(120px, 24vh);
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0 -24px;
    padding: 0 24px;
    overflow-y: auto;
  }

  .body > * {
    flex-shrink: 0;
  }

  p {
    margin: 0;
  }

  h2:focus {
    outline: none;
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
    color: var(--text-muted);
    user-select: text;
  }

  .small {
    font-size: 12px;
  }

  .toggle {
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
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--surface-2);
    font-size: 13px;
  }

  .verify {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .protected {
    display: flex;
    align-items: baseline;
    gap: 6px;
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

  .footer {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .quiet {
    margin-right: auto;
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--text-muted);
    font-size: 12.5px;
    text-align: left;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .quiet:hover:not(:disabled) {
    color: var(--text);
  }

  .quiet:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .progress .mono {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 4px;
  }
</style>
