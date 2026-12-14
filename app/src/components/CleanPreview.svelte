<script lang="ts">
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
  let mode = $state<"trash" | "permanent">("trash");
  let typed = $state("");
  let running = $state(false);
  let progress = $state<api.CleanProgress | null>(null);
  let report = $state<api.CleanReport | null>(null);
  let error = $state("");
  let files = $state<Record<number, { files: string[]; truncated: boolean } | "loading">>({});
  let showRefused = $state(false);

  const needsConfirm = $derived(mode === "permanent" || plan.permanentBytes > 0);
  const confirmed = $derived(typed.trim().toUpperCase() === "DELETE");
  const canRun = $derived(plan.entries.length > 0 && (mode === "trash" || confirmed));

  $effect(() => {
    dialog?.showModal();
  });

  async function toggleFiles(entry: api.PlanEntry) {
    if (files[entry.index]) {
      delete files[entry.index];
      return;
    }
    files[entry.index] = "loading";
    try {
      files[entry.index] = await api.planFiles(plan.planId, entry.index, 500);
    } catch (e) {
      error = api.errorMessage(e);
      delete files[entry.index];
    }
  }

  async function run(runMode: api.Mode) {
    running = true;
    error = "";
    progress = null;
    try {
      report = await api.executeClean(plan.planId, runMode, needsConfirm && confirmed, (p) => (progress = p));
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
    return shortPath(entry.label, ui.home);
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="preview-title">
  <div class="sheet">
    {#if report}
      <h2 id="preview-title">{report.mode === "dryRun" ? "Dry run finished" : "Done"}</h2>
      {#if report.mode === "dryRun"}
        <p>Nothing was changed. Cleaning would free <strong>{formatBytes(plan.totalBytes)}</strong>.</p>
      {:else}
        <p class="big">{formatBytes(report.freedBytes)} freed</p>
        <p class="muted">
          {report.cleaned} cleaned · {report.skipped} skipped · {report.failed} failed
          {#if report.mode === "trash" && report.cleaned > 0}· items are in the trash and can be restored{/if}
        </p>
      {/if}
      {@const problems = report.results.filter((r) => r.outcome.status === "failed" || (r.outcome.status === "skipped" && report?.mode !== "dryRun"))}
      {#if problems.length > 0}
        <ul class="list">
          {#each problems as r (r.label)}
            <li>
              <div class="row">
                <span class="mono path">{label(r)}</span>
                <span class="badge {r.outcome.status === 'failed' ? 'caution' : 'review'}">{r.outcome.status}</span>
              </div>
              <span class="muted small">{r.outcome.status === "failed" ? r.outcome.error : r.outcome.status === "skipped" ? r.outcome.reason : ""}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="actions">
        {#if report.mode === "dryRun"}
          <button class="btn" onclick={() => (report = null)}>Back to review</button>
        {/if}
        <button class="btn primary" onclick={close}>Close</button>
      </div>
    {:else}
      <h2 id="preview-title">Review before cleaning</h2>
      <p class="muted">
        {formatCount(plan.entries.length)} items · <strong>{formatBytes(plan.totalBytes)}</strong>. Check the list: only these
        exact paths will be touched.
      </p>

      <ul class="list entries">
        {#each plan.entries as entry (entry.index)}
          <li>
            <div class="row">
              <span class="mono path" title={entry.label}>{label(entry)}</span>
              {#if entry.permanent}<span class="badge caution">permanent</span>{/if}
              <span class="size">{formatBytes(entry.size)}</span>
              {#if entry.action.type === "delete"}
                <button class="btn small ghost" onclick={() => toggleFiles(entry)} aria-expanded={!!files[entry.index]}>
                  {files[entry.index] ? "Hide files" : "Show files"}
                </button>
              {/if}
            </div>
            {#if files[entry.index] === "loading"}
              <p class="muted small">Listing files…</p>
            {:else if files[entry.index]}
              {@const listing = files[entry.index] as { files: string[]; truncated: boolean }}
              <ul class="files mono">
                {#each listing.files as file (file)}<li>{shortPath(file, ui.home)}</li>{/each}
                {#if listing.truncated}<li class="muted">… more files not shown</li>{/if}
              </ul>
            {/if}
          </li>
        {:else}
          <li class="muted">Nothing can be cleaned.</li>
        {/each}
      </ul>

      {#if plan.refused.length > 0}
        <button class="btn small ghost refused-toggle" onclick={() => (showRefused = !showRefused)}>
          <Icon name="shield" size={14} />
          {plan.refused.length} item{plan.refused.length === 1 ? "" : "s"} will be skipped for safety
        </button>
        {#if showRefused}
          <ul class="list">
            {#each plan.refused as r (r.label)}
              <li><span class="mono path">{shortPath(r.label, ui.home)}</span><span class="muted small">{r.message}</span></li>
            {/each}
          </ul>
        {/if}
      {/if}

      <fieldset>
        <legend class="sr-only">How to clean</legend>
        <label class="choice">
          <input type="radio" name="mode" value="trash" bind:group={mode} />
          <span><strong>Move to Trash</strong> <span class="muted">— recommended, you can restore items</span></span>
        </label>
        <label class="choice">
          <input type="radio" name="mode" value="permanent" bind:group={mode} />
          <span><strong>Delete permanently</strong> <span class="muted">— frees space now, cannot be undone</span></span>
        </label>
      </fieldset>

      {#if plan.permanentBytes > 0}
        <p class="warn"><Icon name="alert" size={14} /> {formatBytes(plan.permanentBytes)} are permanent actions (Docker, emptying the trash) and never go to the trash.{mode === "trash" ? " They are skipped unless you type DELETE below." : ""}</p>
      {/if}
      {#if needsConfirm}
        <label class="confirm">
          Type <strong>DELETE</strong> to allow permanent deletion
          <input type="text" bind:value={typed} autocomplete="off" spellcheck="false" />
        </label>
      {/if}

      {#if running}
        <div class="progress">
          <div class="track"><div class="fill" style:width="{progress ? (progress.done / Math.max(1, progress.total)) * 100 : 0}%"></div></div>
          <span class="muted small mono">{progress?.current ? shortPath(progress.current, ui.home) : "Starting…"}</span>
        </div>
      {/if}
      {#if error}<p class="error">{error}</p>{/if}

      <div class="actions">
        {#if running}
          <button class="btn" onclick={() => api.cancelOperation()}>Stop</button>
        {/if}
        <button class="btn" onclick={close} disabled={running}>Cancel</button>
        <button class="btn" onclick={() => run("dryRun")} disabled={running || plan.entries.length === 0}>Dry run</button>
        <button
          class="btn {mode === 'permanent' ? 'danger' : 'primary'}"
          onclick={() => run(mode)}
          disabled={running || !canRun}
        >
          <Icon name="trash" size={16} />
          {mode === "permanent" ? "Delete permanently" : "Move to Trash"}
        </button>
      </div>
    {/if}
  </div>
</dialog>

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

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
</style>
