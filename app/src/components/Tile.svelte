<script lang="ts">
  // One area of the computer at a glance: a number, what it is made of, and a way in.
  import Icon from "./Icon.svelte";

  export interface Part {
    label: string;
    /** Share of the bar; without it the row is only text. */
    size?: number;
    text: string;
  }

  let {
    icon,
    title,
    sub,
    value = "",
    parts = [],
    total = 0,
    busy = false,
    onclick,
  }: {
    icon: string;
    title: string;
    sub: string;
    value?: string;
    parts?: Part[];
    /** What the whole bar stands for; the parts cover some of it. */
    total?: number;
    busy?: boolean;
    onclick: () => void;
  } = $props();

  const bar = $derived(total > 0 && parts.some((p) => p.size));
</script>

<button class="card tile" {onclick} aria-busy={busy}>
  <span class="head">
    <span class="icon"><Icon name={icon} size={17} /></span>
    <span class="names">
      <strong>{title}</strong>
      <span class="muted sub">{sub}</span>
    </span>
    {#if busy}<span class="spinner" aria-hidden="true"></span>{:else if value}<span class="value">{value}</span>{/if}
    <span class="go"><Icon name="chevron" size={14} /></span>
  </span>
  {#if bar}
    <span class="bar" aria-hidden="true">
      {#each parts as part, i (i)}<span class="s{i}" style:flex-grow={(part.size ?? 0) / total}></span>{/each}
    </span>
  {/if}
  {#each parts as part, i (i)}
    <span class="row">
      {#if bar}<span class="dot s{i}" aria-hidden="true"></span>{/if}
      <span class="label">{part.label}</span>
      <span class="muted amount">{part.text}</span>
    </span>
  {/each}
</button>

<style>
  .tile {
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
    padding: 14px;
    text-align: left;
    transition: border-color 0.12s ease;
  }

  .tile:hover {
    border-color: var(--border-strong);
  }

  .tile:hover .go {
    color: var(--text);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 3px;
  }

  .icon {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    background: var(--surface-2);
    color: var(--text-muted);
  }

  .names {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }

  .names > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    font-size: 12px;
  }

  .value {
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .go {
    display: flex;
    color: var(--border-strong);
  }

  .bar {
    display: flex;
    gap: 2px;
    height: 6px;
    margin-bottom: 2px;
    border-radius: 999px;
    background: var(--surface-3);
    overflow: hidden;
  }

  .bar span {
    flex-basis: 0;
    min-width: 2px;
  }

  .s0 {
    background: var(--accent);
  }

  .s1 {
    background: color-mix(in srgb, var(--accent) 60%, var(--surface));
  }

  .s2 {
    background: color-mix(in srgb, var(--accent) 32%, var(--surface));
  }

  .row {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-size: 12.5px;
  }

  .dot {
    flex-shrink: 0;
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .amount {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .spinner {
    width: 16px;
    height: 16px;
    border: 2px solid var(--surface-3);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }
</style>
