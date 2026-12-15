<script lang="ts">
  import { t, tn, tb } from "../lib/i18n.svelte";
  import { SvelteSet } from "svelte/reactivity";
  import * as api from "../lib/api";
  import { formatBytes, formatDateTime, shortPath } from "../lib/format";
  import { ui } from "../lib/app.svelte";

  let records = $state<api.HistoryRecord[]>([]);
  let loading = $state(true);
  let error = $state("");
  const open = new SvelteSet<number>();

  $effect(() => {
    api
      .cleanHistory()
      .then((r) => (records = r))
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

  const totalFreed = $derived(records.filter((r) => r.mode !== "dryRun").reduce((sum, r) => sum + r.freedBytes, 0));

  function toggle(i: number) {
    if (open.has(i)) open.delete(i);
    else open.add(i);
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t("History")}</h1>
      <p class="muted">{t("Every clean is logged on this computer only: what, when and how much.")}</p>
    </div>
    {#if records.length > 0}
      <div class="total">
        <span class="muted">{t("Freed so far")}</span>
        <strong>{formatBytes(totalFreed)}</strong>
      </div>
    {/if}
  </header>

  {#if loading}
    <p class="muted">{t("Loading…")}</p>
  {:else if error}
    <p class="error">{tb(error)}</p>
  {:else if records.length === 0}
    <div class="card empty"><p class="muted">{t("No cleans yet.")}</p></div>
  {:else}
    <ul class="card records">
      {#each records as record, i (record.startedAt + ":" + i)}
        <li>
          <button class="summary" onclick={() => toggle(i)} aria-expanded={open.has(i)}>
            <span class="when">{formatDateTime(record.startedAt)}</span>
            <span class="badge {record.mode === 'permanent' ? 'caution' : 'neutral'}">{t(MODE_LABEL[record.mode])}</span>
            <span class="muted">{tn(record.cleaned, "{count} item", "{count} items", { count: record.cleaned })}{record.failed ? ` · ${t("{count} failed", { count: record.failed })}` : ""} · {tb(record.source)}</span>
            <span class="freed">{formatBytes(record.freedBytes)}</span>
          </button>
          {#if open.has(i)}
            <ul class="items">
              {#each record.results as r, j (j)}
                <li>
                  <span class="mono path">{shortPath(r.label, ui.home)}</span>
                  <span class="muted small">{t(OUTCOME_LABEL[r.outcome.status] ?? r.outcome.status)}</span>
                  <span class="small">{formatBytes(r.size)}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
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

  .empty {
    padding: 18px;
  }

  .empty p {
    margin: 0;
  }

  .records {
    list-style: none;
    margin: 0;
    padding: 4px 0;
  }

  .records > li + li {
    border-top: 1px solid var(--border);
  }

  .summary {
    display: grid;
    grid-template-columns: 190px auto 1fr auto;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 16px;
    border: 0;
    background: none;
    text-align: left;
  }

  .summary:hover {
    background: var(--surface-2);
  }

  .freed {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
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
