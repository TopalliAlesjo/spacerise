<script lang="ts">
  // Offers to delete for good what one clean moved to the Trash, and says how that went.
  import { t, tb, tn } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { purges, purging, ui } from "../lib/app.svelte";
  import { formatBytes, formatCount, shortPath } from "../lib/format";

  /** `quiet`: the page tells screen readers itself, apart from errors. */
  let { id, count, size, quiet = false }: { id: string; count: number; size: number; quiet?: boolean } = $props();

  const purge = $derived(purges[id]);
  const problems = $derived(purge?.report?.problems ?? []);
</script>

<div class="free" role={quiet ? undefined : "status"}>
  {#if purge?.running}
    <p class="muted">{t("Freeing the space…")}</p>
  {:else if purge?.report}
    {#if purge.report.deleted > 0}
      <p class="ok"><Icon name="check" size={14} /> {t("{size} freed", { size: formatBytes(purge.report.bytes) })}</p>
    {:else if problems.length === 0}
      <p class="muted">{t("These items were no longer in the Trash.")}</p>
    {/if}
    {#if problems.length > 0}
      <p>{tn(problems.length, "{count} item could not be deleted and is still in the Trash.", "{count} items could not be deleted and are still in the Trash.", { count: formatCount(problems.length) })}</p>
      <ul>
        {#each problems as p, i (i)}
          <li><span class="mono path">{shortPath(p.path, ui.home)}</span> <span class="muted">{tb(p.message)}</span></li>
        {/each}
      </ul>
    {/if}
  {:else}
    <p class="offer">
      <span class="grow">{t("The space is freed when you empty the Trash. Until then you can restore the items.")}</span>
      <button class="btn" onclick={() => (purging.ask = { id, count, size })}>{t("Free {size} now…", { size: formatBytes(size) })}</button>
    </p>
    {#if purge?.error}<p class="error" role={quiet ? "alert" : undefined}>{t("Could not free the space: {error}", { error: tb(purge.error) })}</p>{/if}
  {/if}
</div>

<style>
  .free {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  p {
    margin: 0;
  }

  .offer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 16px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface-2);
  }

  .grow {
    flex: 1 1 260px;
  }

  .ok {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--safe);
    font-weight: 600;
  }

  .error {
    color: var(--danger);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 4px 8px;
    max-height: 160px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 8px;
    font-size: 12px;
  }

  .path {
    overflow-wrap: anywhere;
  }
</style>
