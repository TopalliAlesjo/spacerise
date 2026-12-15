<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  // What kinds of files fill a folder: one stacked bar and a compact legend.
  import * as api from "../lib/api";
  import { formatBytes, formatPercent } from "../lib/format";

  let { nodeId, refresh = 0 }: { nodeId: number; refresh?: number } = $props();

  let totals = $state<api.TypeTotal[]>([]);

  $effect(() => {
    const id = nodeId;
    void refresh;
    api
      .fileTypes(id)
      .then((t) => {
        if (id === nodeId) totals = t;
      })
      .catch(() => (totals = []));
  });

  const sum = $derived(totals.reduce((s, t) => s + t.size, 0));
  const info = (id: api.FileType) => api.FILE_TYPES.find((t) => t.id === id) ?? api.FILE_TYPES[7];
</script>

{#if sum > 0}
  <div class="types" aria-label={t("File types in this folder")}>
    <div class="bar" role="img" aria-label={totals.map((x) => `${t(info(x.fileType).label)} ${formatPercent(x.size, sum)}`).join(", ")}>
      {#each totals as x (x.fileType)}
        <span style:width="{(x.size / sum) * 100}%" style:background={info(x.fileType).color} title="{t(info(x.fileType).label)}: {formatBytes(x.size)}"></span>
      {/each}
    </div>
    <ul>
      {#each totals.slice(0, 5) as x (x.fileType)}
        <li>
          <span class="dot" style:background={info(x.fileType).color}></span>
          {t(info(x.fileType).label)}
          <span class="muted">{formatBytes(x.size)}</span>
        </li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .types {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }

  .bar {
    display: flex;
    flex: 0 0 180px;
    height: 8px;
    border-radius: 999px;
    overflow: hidden;
    background: var(--surface-2);
  }

  .bar span {
    height: 100%;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
  }

  li {
    display: flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
</style>
