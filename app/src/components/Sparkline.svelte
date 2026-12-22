<script lang="ts">
  // Free space of a disk over time: one thin line, its range and a sentence that says it all.
  import { t } from "../lib/i18n.svelte";
  import type { DiskPoint } from "../lib/api";
  import { trendText } from "../lib/disks";
  import { formatBytes, formatDate } from "../lib/format";

  let { points }: { points: DiskPoint[] } = $props();

  let width = $state(0);
  const W = $derived(width || 240);
  const H = 40;
  const PAD = 6;

  const summary = $derived(trendText(points));
  const shape = $derived.by(() => {
    const free = points.map((p) => p.available);
    const low = Math.min(...free);
    const high = Math.max(...free);
    // A tiny change must look tiny: the scale never covers less than 5% of the disk.
    const span = Math.max(high - low, points[points.length - 1].total * 0.05, 1);
    const base = (high + low) / 2 - span / 2;
    const start = points[0].time;
    const time = Math.max(1, points[points.length - 1].time - start);
    return points.map((p) => ({
      x: PAD + ((p.time - start) / time) * (W - 2 * PAD),
      y: H - PAD - ((p.available - base) / span) * (H - 2 * PAD),
    }));
  });
  const line = $derived(shape.map((p, i) => `${i ? "L" : "M"}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(""));
  const end = $derived(shape[shape.length - 1]);

  let hover = $state<number | null>(null);
  const shown = $derived(hover !== null && hover < points.length ? hover : null);

  function onMove(e: PointerEvent & { currentTarget: SVGSVGElement }) {
    const box = e.currentTarget.getBoundingClientRect();
    const x = ((e.clientX - box.left) / box.width) * W;
    hover = shape.reduce((best, p, i) => (Math.abs(p.x - x) < Math.abs(shape[best].x - x) ? i : best), 0);
  }
</script>

<div class="trend" bind:clientWidth={width}>
  <svg
    viewBox="0 0 {W} {H}"
    role="img"
    aria-label={t("Free space over time: {summary}", { summary })}
    onpointermove={onMove}
    onpointerleave={() => (hover = null)}
  >
    <path class="area" d="{line}L{end.x.toFixed(1)} {H}L{shape[0].x.toFixed(1)} {H}Z" />
    <path class="line" d={line} />
    {#if shown !== null}<line class="cross" x1={shape[shown].x} x2={shape[shown].x} y1="0" y2={H} />{/if}
    <circle cx={(shown !== null ? shape[shown] : end).x} cy={(shown !== null ? shape[shown] : end).y} r="4" />
  </svg>
  <span class="text">
    {#if shown !== null}
      {t("{date}: {size} free", { date: formatDate(points[shown].time), size: formatBytes(points[shown].available) })}
    {:else}
      {summary}
    {/if}
  </span>
</div>

<style>
  .trend {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  svg {
    display: block;
    width: 100%;
    height: 40px;
  }

  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }

  .area {
    fill: var(--accent);
    opacity: 0.1;
  }

  .cross {
    stroke: var(--border-strong);
  }

  circle {
    fill: var(--accent);
    stroke: var(--surface);
    stroke-width: 2;
  }

  .text {
    font-size: 12.5px;
    color: var(--text-muted);
  }
</style>
