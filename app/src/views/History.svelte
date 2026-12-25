<script lang="ts" module>
  import * as api from "../lib/api";

  // Kept while the app is open: coming back shows the last answer at once, then the new one.
  let records = $state<api.HistoryRecord[]>([]);
  let loading = $state(true);
</script>

<script lang="ts">
  import { t, tn, tb } from "../lib/i18n.svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { formatBytes, formatCount, formatDateTime, shortPath } from "../lib/format";
  import { historyOptions, openTrash, preview, purges, restores, ui, undoClean } from "../lib/app.svelte";
  import Changes from "../components/Changes.svelte";
  import FreeNow from "../components/FreeNow.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import Icon from "../components/Icon.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import RestoreResult from "../components/RestoreResult.svelte";

  let error = $state("");
  const open = new SvelteSet<string>();

  $effect(() => {
    void preview.cleans; // read again after a clean or an undo
    api
      .cleanHistory()
      .then((r) => {
        records = r;
        error = "";
      })
      .catch((e) => (error = api.errorMessage(e)))
      .finally(() => (loading = false));
  });

  const MODE_LABEL: Record<api.Mode, string> = {
    trash: "Moved to trash",
    permanent: "Deleted permanently",
    dryRun: "Dry run",
  };

  const OUTCOME_LABEL: Record<string, string> = {
    trashed: "Moved to trash",
    deleted: "Deleted",
    skipped: "Skipped",
    failed: "Failed",
  };

  const restoredItems = (record: api.HistoryRecord) => record.results.filter((r) => r.restored);

  /** What a clean removed and was not put back since. */
  const stillCleaned = (record: api.HistoryRecord) => Math.max(0, record.freedBytes - restoredItems(record).reduce((sum, r) => sum + r.size, 0));

  const totalCleaned = $derived(records.filter((r) => r.mode !== "dryRun").reduce((sum, r) => sum + stillCleaned(r), 0));

  const inTrash = (record: api.HistoryRecord) => record.results.filter((r) => r.outcome.status === "trashed" && !r.restored).reduce((sum, r) => sum + r.size, 0);

  /** Items moved to the trash still take up space until it is emptied. */
  const usedTrash = $derived(records.some((r) => r.restorable > 0));

  /** Keeps the amounts in line when some entries have an Undo button. */
  const anyUndo = $derived(records.some((r) => r.restorable > 0));

  // What screen readers are told: that an undo or a purge began, then how it went.
  const restoring = $derived(Object.values(restores).some((r) => r.running));
  const freeing = $derived(Object.values(purges).some((p) => p.running));
  let last = $state<{ kind: "undo" | "purge"; id: string } | null>(null);
  $effect(() => {
    const undoing = Object.keys(restores).find((id) => restores[id].running);
    const purging = Object.keys(purges).find((id) => purges[id].running);
    if (undoing) last = { kind: "undo", id: undoing };
    else if (purging) last = { kind: "purge", id: purging };
  });
  const outcome = $derived.by(() => {
    if (last?.kind === "undo") {
      const report = restores[last.id]?.report;
      if (!report) return "";
      return report.restored > 0
        ? tn(report.restored, "{count} item is back where it was ({size}).", "{count} items are back where they were ({size}).", { count: formatCount(report.restored), size: formatBytes(report.bytes) })
        : t("Nothing was put back.");
    }
    const report = last && purges[last.id]?.report;
    if (!report) return "";
    const stay = report.problems.length;
    return [
      report.deleted > 0 && `${t("{size} freed", { size: formatBytes(report.bytes) })}.`,
      stay > 0 && tn(stay, "{count} item could not be deleted and is still in the Trash.", "{count} items could not be deleted and are still in the Trash.", { count: formatCount(stay) }),
      report.deleted === 0 && stay === 0 && t("These items were no longer in the Trash."),
    ].filter(Boolean).join(" ");
  });

  function toggle(id: string) {
    if (open.has(id)) open.delete(id);
    else open.add(id);
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t("History")}</h1>
      <p class="muted">{t("What you cleaned and what changed. It stays on this computer.")}</p>
    </div>
    {#if records.length > 0 && historyOptions.tab === "cleans"}
      <div class="total">
        <span class="muted">{t("Cleaned so far")}</span>
        <strong>{formatBytes(totalCleaned)}</strong>
      </div>
    {/if}
  </header>

  <div class="tabs" role="group" aria-label={t("History")}>
    <button aria-pressed={historyOptions.tab === "cleans"} class:active={historyOptions.tab === "cleans"} onclick={() => (historyOptions.tab = "cleans")}>{t("Cleans")}</button>
    <button aria-pressed={historyOptions.tab === "changes"} class:active={historyOptions.tab === "changes"} onclick={() => (historyOptions.tab = "changes")}>{t("What changed")}</button>
  </div>

  <PageStatus running={restoring || freeing} start={restoring ? t("Putting the items back…") : t("Freeing the space…")} end={outcome} />

  {#if historyOptions.tab === "changes"}
    <Changes />
  {:else}
  {#if usedTrash}
    <div class="trash-note">
      <span class="muted">{t("Items moved to the Trash free up space only when you empty it.")}</span>
      <button class="btn small" onclick={openTrash}><Icon name="trash" size={14} /> {t("Open Trash")}</button>
    </div>
  {/if}

  {#if loading}
    <p class="muted">{t("Loading…")}</p>
  {:else if error}
    <p class="error" role="alert">{tb(error)}</p>
  {:else if records.length === 0}
    <EmptyState icon="history" heading={t("No cleans yet.")} body={t("After your first clean, you will find here what was removed and when.")} />
  {:else}
    <ul class="card records">
      {#each records as record, i (record.id + ":" + i)}
        {@const back = restoredItems(record).length}
        <li>
          <div class="entry" class:with-undo={anyUndo}>
            <button class="summary" onclick={() => toggle(record.id)} aria-expanded={open.has(record.id)}>
              <span class="when">{formatDateTime(record.startedAt)}</span>
              <span class="badges"><span class="badge {record.mode === 'permanent' ? 'caution' : 'neutral'}">{t(MODE_LABEL[record.mode])}</span>{#if record.unfinished}<span class="badge review">{t("Interrupted")}</span>{/if}</span>
              <span class="muted info">{tn(record.cleaned, "{count} item", "{count} items", { count: record.cleaned })}{record.failed ? ` · ${tn(record.failed, "{count} failed", "{count} items failed", { count: record.failed })}` : ""}{back ? ` · ${tn(back, "{count} item put back", "{count} items put back", { count: formatCount(back) })}` : ""} · {tb(record.source)}</span>
              <span class="amount">{formatBytes(stillCleaned(record))}</span>
            </button>
            {#if record.restorable > 0}
              <button
                class="btn small undo"
                aria-disabled={restores[record.id]?.running}
                title={tn(record.restorable, "Puts {count} item back where it was", "Puts {count} items back where they were", { count: formatCount(record.restorable) })}
                onclick={() => undoClean(record.id)}
              >
                <Icon name="undo" size={14} />
                {t("Undo clean")}
              </button>
            {/if}
          </div>
          {#if restores[record.id]}<div class="restore"><RestoreResult restore={restores[record.id]} quiet /></div>{/if}
          {#if purges[record.id] || (open.has(record.id) && record.restorable > 0)}
            <div class="restore"><FreeNow id={record.id} count={record.restorable} size={inTrash(record)} quiet /></div>
          {/if}
          {#if open.has(record.id)}
            {#if record.unfinished}<p class="muted small cut">{t("Spacerise stopped before this clean ended. This is what it had done until then.")}</p>{/if}
            <ul class="items">
              {#each record.results as r, j (j)}
                <li>
                  <span class="mono path">{shortPath(r.path ? r.label : tb(r.label), ui.home)}</span>
                  <span class="muted small">{r.restored ? t("Put back") : r.partlyFreed > 0 ? t("Partly removed") : t(OUTCOME_LABEL[r.outcome.status] ?? r.outcome.status)}</span>
                  <span class="small">{formatBytes(r.partlyFreed || r.size)}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {/if}
</section>

<style>
  .page {
    padding: 28px 32px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 980px;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
  }

  header p {
    margin: 4px 0 0;
  }

  .tabs {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--surface-2);
    width: fit-content;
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

  .total {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 12px;
  }

  .total strong {
    font-size: 24px;
    color: var(--safe);
  }

  .total span,
  .total strong {
    white-space: nowrap;
  }

  .trash-note {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 12px;
    font-size: 13px;
  }

  .records {
    list-style: none;
    margin: 0;
    padding: 4px 0;
  }

  .records > li + li {
    border-top: 1px solid var(--border);
  }

  .entry {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-items: center;
  }

  .entry.with-undo {
    grid-template-columns: minmax(0, 1fr) 152px;
  }

  .undo {
    justify-self: end;
    margin-right: 16px;
  }

  .restore {
    padding: 0 16px 10px;
  }

  .summary {
    display: grid;
    grid-template-columns: 170px auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 16px;
    border: 0;
    background: none;
    text-align: left;
  }

  .summary:focus-visible {
    outline-offset: -2px;
    border-radius: 8px;
  }

  .summary:hover {
    background: var(--surface-2);
  }

  @media (max-width: 900px) {
    .summary {
      grid-template-columns: auto minmax(0, 1fr) auto;
      gap: 4px 12px;
    }

    .entry.with-undo {
      grid-template-columns: minmax(0, 1fr);
    }

    .undo {
      justify-self: start;
      margin: 0 16px 10px;
    }

    .summary .when {
      grid-area: 1 / 1 / 2 / 3;
    }

    .summary .badges {
      grid-area: 2 / 1;
    }

    .summary .info {
      grid-area: 2 / 2;
    }

    .summary .amount {
      grid-area: 1 / 3 / 3 / 4;
    }
  }

  .amount {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .badges {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }

  .cut {
    margin: 0 16px 8px;
  }

  .items {
    list-style: none;
    margin: 0 16px 10px;
    padding: 0;
    max-height: 260px;
    overflow-y: auto;
  }

  .items li {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 3px 0;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .small {
    font-size: 12px;
  }

  .error {
    color: var(--danger);
  }
</style>
