<script lang="ts">
  // What an undo did: how much came back, and why the rest did not.
  import { t, tb, tn } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { RestoreStatus } from "../lib/api";
  import type { Restore } from "../lib/app.svelte";
  import { ui } from "../lib/app.svelte";
  import { formatBytes, formatCount, shortPath } from "../lib/format";

  /** `quiet`: the page tells screen readers itself, apart from errors. */
  let { restore, quiet = false }: { restore: Restore; quiet?: boolean } = $props();

  const problems = $derived(restore.report?.results.filter((r) => r.status !== "restored") ?? []);
  const missing = $derived(problems.filter((r) => r.status === "missing").length);
  const occupied = $derived(problems.filter((r) => r.status === "occupied").length);
  const failed = $derived(problems.filter((r) => r.status === "failed").length);

  const STATUS_LABEL: Record<RestoreStatus, string> = {
    restored: "Put back",
    missing: "No longer in the Trash",
    occupied: "Something is already there",
    failed: "Failed",
  };
</script>

<div class="result" role={quiet ? undefined : "status"}>
  {#if restore.running}
    <p class="muted">{t("Putting the items back…")}</p>
  {:else if restore.error}
    <p class="error" role={quiet ? "alert" : undefined}><Icon name="alert" size={14} /> <span>{t("Could not undo: {error}", { error: tb(restore.error) })}</span></p>
  {:else if restore.report}
    {@const report = restore.report}
    {#if report.restored > 0}
      <p class="ok">
        <Icon name="check" size={14} />
        <span>{tn(report.restored, "{count} item is back where it was ({size}).", "{count} items are back where they were ({size}).", { count: formatCount(report.restored), size: formatBytes(report.bytes) })}</span>
      </p>
    {:else}
      <p><Icon name="alert" size={14} /> <span>{t("Nothing was put back.")}</span></p>
    {/if}
    {#if missing > 0}
      <p class="muted">{tn(missing, "{count} item is no longer in the Trash: it was emptied or moved.", "{count} items are no longer in the Trash: they were emptied or moved.", { count: formatCount(missing) })}</p>
    {/if}
    {#if occupied > 0}
      <p class="muted">{tn(occupied, "{count} item stays in the Trash: something is already in its place, and Spacerise never overwrites.", "{count} items stay in the Trash: something is already in their place, and Spacerise never overwrites.", { count: formatCount(occupied) })}</p>
    {/if}
    {#if failed > 0}
      <p class="muted">{tn(failed, "{count} item could not be put back.", "{count} items could not be put back.", { count: formatCount(failed) })}</p>
    {/if}
    {#if problems.length > 0}
      <ul>
        {#each problems as r, i (i)}
          <li>
            <span class="mono path" title={r.path}>{shortPath(r.path, ui.home)}</span>
            <span class="muted">{r.status === "failed" && r.message ? tb(r.message) : t(STATUS_LABEL[r.status])}</span>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .result {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
  }

  p {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin: 0;
  }

  p :global(svg) {
    align-self: center;
  }

  .ok {
    color: var(--safe);
    font-weight: 600;
  }

  .error {
    color: var(--danger);
  }

  ul {
    list-style: none;
    margin: 4px 0 0;
    padding: 4px 8px;
    max-height: 160px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  li {
    display: flex;
    justify-content: space-between;
    gap: 2px 12px;
    flex-wrap: wrap;
    padding: 3px 0;
    font-size: 12px;
  }

  .path {
    min-width: 0;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
