<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  let { used, total, height = 8 }: { used: number; total: number; height?: number } = $props();
  const ratio = $derived(total > 0 ? Math.min(1, used / total) : 0);
  const level = $derived(ratio > 0.9 ? "high" : ratio > 0.75 ? "mid" : "low");
</script>

<div
  class="track"
  style:height="{height}px"
  role="meter"
  aria-valuemin={0}
  aria-valuemax={100}
  aria-valuenow={Math.round(ratio * 100)}
  aria-label={t("Space used")}
>
  <div class="fill {level}" style:width="{ratio * 100}%"></div>
</div>

<style>
  .track {
    width: 100%;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    transition: width 0.3s ease;
  }

  .fill.mid {
    background: var(--review);
  }

  .fill.high {
    background: var(--danger);
  }
</style>
