<script lang="ts">
  import { t, tb } from "../lib/i18n.svelte";
  // Interactive treemap drawn on a canvas: fast with thousands of rectangles.
  // Keyboard: arrows move between the top-level blocks, Enter opens a folder, Backspace goes
  // up. Screen readers get the blocks as a listbox (hidden options + aria-activedescendant).
  import { hierarchy, treemap as d3treemap, treemapSquarify, type HierarchyRectangularNode } from "d3-hierarchy";
  import * as api from "../lib/api";
  import { formatBytes } from "../lib/format";
  import { ui } from "../lib/app.svelte";

  let {
    rootId,
    onOpen,
    onUp,
  }: { rootId: number; onOpen: (id: number) => void; onUp?: () => void } = $props();

  type Rect = HierarchyRectangularNode<api.TreemapNode>;

  // Hues that stay readable in light and dark themes.
  const HUES = [217, 162, 32, 280, 348, 190, 95, 12, 250, 130];
  const HEADER = 18;

  let container = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let data = $state<api.TreemapNode | null>(null);
  let width = $state(0);
  let height = $state(0);
  let darkMedia = $state(window.matchMedia("(prefers-color-scheme: dark)").matches);
  let hovered = $state<Rect | null>(null);
  let mouse = $state({ x: 0, y: 0 });
  let rects: Rect[] = [];
  /** Top-level blocks, largest first: the ones the keyboard moves between. */
  let tops = $state<Rect[]>([]);
  let focused = $state(-1);
  let hasFocus = $state(false);

  const isDark = $derived(ui.theme === "dark" || (ui.theme === "system" && darkMedia));

  // The folder shown before: after going up, the keyboard focus returns to it.
  let lastRoot = -1;
  let cameFrom = -1;

  $effect(() => {
    const id = rootId;
    cameFrom = lastRoot;
    lastRoot = id;
    api
      .treemap(id, 2, 120)
      .then((d) => {
        if (id === rootId) data = d;
      })
      .catch(() => (data = null));
  });

  $effect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = (e: MediaQueryListEvent) => (darkMedia = e.matches);
    media.addEventListener("change", listener);
    return () => media.removeEventListener("change", listener);
  });

  $effect(() => {
    if (!container) return;
    const observer = new ResizeObserver(([entry]) => {
      width = Math.floor(entry.contentRect.width);
      height = Math.floor(entry.contentRect.height);
    });
    observer.observe(container);
    return () => observer.disconnect();
  });

  // Shades chosen so labels keep at least 4.5:1 contrast for every hue (WCAG AA):
  // dark theme 22–28% lightness under light text, light theme 72–80% under dark text.
  function color(hue: number, depth: number, index: number, dark: boolean): string {
    if (depth <= 1) return dark ? `hsl(${hue} 40% 16%)` : `hsl(${hue} 70% 91%)`;
    const step = index % 3;
    return dark ? `hsl(${hue} 55% ${22 + step * 3}%)` : `hsl(${hue} 70% ${80 - step * 4}%)`;
  }

  function hueOf(node: Rect): number {
    let top = node;
    while (top.depth > 1 && top.parent) top = top.parent;
    const index = top.parent ? top.parent.children!.indexOf(top) : 0;
    return HUES[index % HUES.length];
  }

  function draw() {
    if (!canvas || !data || width === 0 || height === 0) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = width * dpr;
    canvas.height = height * dpr;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);

    const root = hierarchy(data, (d) => d.children)
      .sum((d) => (d.children && d.children.length ? 0 : d.size))
      .sort((a, b) => (b.value ?? 0) - (a.value ?? 0));
    const layout = d3treemap<api.TreemapNode>()
      .size([width, height])
      .tile(treemapSquarify.ratio(1.3))
      .paddingInner(2)
      .paddingTop((n) => (n.depth === 1 && n.children ? HEADER : 0))
      .paddingLeft((n) => (n.depth === 1 && n.children ? 3 : 0))
      .paddingRight((n) => (n.depth === 1 && n.children ? 3 : 0))
      .paddingBottom((n) => (n.depth === 1 && n.children ? 3 : 0));
    const laid = layout(root);
    rects = laid.descendants().filter((n) => n.depth > 0);
    const nextTops = rects.filter((n) => n.depth === 1);
    if (nextTops.length !== tops.length || nextTops.some((n, i) => n.data !== tops[i]?.data)) {
      tops = nextTops;
      const back = nextTops.findIndex((n) => n.data.id === cameFrom);
      focused = hasFocus && nextTops.length ? Math.max(back, 0) : -1;
    }

    const dark = isDark;
    const theme = getComputedStyle(document.documentElement);
    const token = (name: string, fallback: string) => theme.getPropertyValue(name).trim() || fallback;
    const text = token("--text", dark ? "#e8eaee" : "#16181d");
    const accent = token("--accent", "#1f5fd6");
    const empty = token("--surface-3", dark ? "#2e333c" : "#e3e7ed");
    ctx.font = "12px system-ui, -apple-system, Segoe UI, sans-serif";
    ctx.textBaseline = "middle";

    for (const node of rects) {
      const w = node.x1 - node.x0;
      const h = node.y1 - node.y0;
      if (w < 1 || h < 1) continue;
      const hue = hueOf(node);
      const index = node.parent ? node.parent.children!.indexOf(node) : 0;
      const isGroup = node.depth === 1 && !!node.children;
      ctx.fillStyle =
        node.data.id === null ? empty : color(hue, isGroup ? 1 : 2, index, dark);
      ctx.beginPath();
      ctx.roundRect(node.x0, node.y0, w, h, isGroup ? 5 : 3);
      ctx.fill();
      if (hovered && hovered.data === node.data) {
        ctx.strokeStyle = text;
        ctx.lineWidth = 2;
        ctx.stroke();
      }
      if (hasFocus && focused >= 0 && tops[focused]?.data === node.data) {
        ctx.strokeStyle = accent;
        ctx.lineWidth = 3;
        ctx.stroke();
      }

      const label = node.data.id === null ? tb(node.data.name) : node.data.name;
      const sizeText = formatBytes(node.value ?? 0);
      if (isGroup && w > 50) {
        ctx.fillStyle = text;
        ctx.font = "600 12px system-ui, -apple-system, Segoe UI, sans-serif";
        fitText(ctx, `${label}  ${sizeText}`, node.x0 + 6, node.y0 + HEADER / 2 + 1, w - 10);
      } else if (!isGroup && w > 46 && h > 22) {
        ctx.fillStyle = text;
        ctx.font = "12px system-ui, -apple-system, Segoe UI, sans-serif";
        fitText(ctx, label, node.x0 + 5, node.y0 + 11, w - 9);
        if (h > 36) {
          ctx.globalAlpha = 0.7;
          fitText(ctx, sizeText, node.x0 + 5, node.y0 + 26, w - 9);
          ctx.globalAlpha = 1;
        }
      }
    }
  }

  function fitText(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, max: number) {
    if (ctx.measureText(text).width <= max) {
      ctx.fillText(text, x, y);
      return;
    }
    let lo = 0;
    let hi = text.length;
    while (lo < hi) {
      const mid = Math.ceil((lo + hi) / 2);
      if (ctx.measureText(text.slice(0, mid) + "…").width <= max) lo = mid;
      else hi = mid - 1;
    }
    if (lo > 0) ctx.fillText(text.slice(0, lo) + "…", x, y);
  }

  function hit(x: number, y: number): Rect | null {
    for (let i = rects.length - 1; i >= 0; i--) {
      const r = rects[i];
      if (x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1) return r;
    }
    return null;
  }

  $effect(() => {
    // Redraw when data, size, theme or hover change.
    void data;
    void width;
    void height;
    void isDark;
    void hovered;
    void focused;
    void hasFocus;
    draw();
  });

  $effect(() => {
    const el = canvas;
    if (!el) return;
    const move = (e: MouseEvent) => {
      const box = el.getBoundingClientRect();
      mouse = { x: e.clientX - box.left, y: e.clientY - box.top };
      const node = hit(mouse.x, mouse.y);
      if (node?.data !== hovered?.data) hovered = node;
      el.style.cursor = node && target(node) !== null ? "pointer" : "default";
    };
    const leave = () => (hovered = null);
    const click = (e: MouseEvent) => {
      const box = el.getBoundingClientRect();
      const node = hit(e.clientX - box.left, e.clientY - box.top);
      const id = node ? target(node) : null;
      if (id !== null) onOpen(id);
    };
    el.addEventListener("mousemove", move);
    el.addEventListener("mouseleave", leave);
    el.addEventListener("click", click);
    return () => {
      el.removeEventListener("mousemove", move);
      el.removeEventListener("mouseleave", leave);
      el.removeEventListener("click", click);
    };
  });

  /** Clicking drills into the top-level folder that contains the point. */
  function target(node: Rect): number | null {
    let top = node;
    while (top.depth > 1 && top.parent) top = top.parent;
    return top.data.kind === "dir" && top.data.id !== null ? top.data.id : null;
  }

  function onKeydown(e: KeyboardEvent) {
    const n = tops.length;
    let handled = true;
    switch (e.key) {
      case "ArrowRight":
      case "ArrowDown":
        if (n) focused = Math.min(focused + 1, n - 1);
        break;
      case "ArrowLeft":
      case "ArrowUp":
        if (n) focused = Math.max(focused - 1, 0);
        break;
      case "Home":
        if (n) focused = 0;
        break;
      case "End":
        if (n) focused = n - 1;
        break;
      case "Enter":
      case " ": {
        const node = tops[focused];
        const id = node ? target(node) : null;
        if (id !== null) onOpen(id);
        break;
      }
      case "Backspace":
      case "Escape":
        onUp?.();
        break;
      default:
        handled = false;
    }
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  const focusedNode = $derived(hasFocus && focused >= 0 ? tops[focused] : null);
  const shown = $derived(hovered ?? focusedNode);
  const anchor = $derived(
    hovered ? mouse : focusedNode ? { x: focusedNode.x0 + 6, y: focusedNode.y0 + 6 } : mouse,
  );

  const tooltipLeft = $derived(Math.min(anchor.x + 14, Math.max(0, width - 260)));
  const tooltipTop = $derived(Math.min(anchor.y + 14, Math.max(0, height - 60)));
</script>

<div
  class="treemap"
  bind:this={container}
  role="listbox"
  tabindex="0"
  aria-label={t("Treemap of the current folder. Arrow keys move between blocks, Enter opens a folder, Backspace goes up.")}
  aria-activedescendant={focused >= 0 && tops[focused] ? `treemap-item-${focused}` : undefined}
  onkeydown={onKeydown}
  onfocus={() => {
    hasFocus = true;
    if (focused < 0 && tops.length) focused = 0;
  }}
  onblur={() => (hasFocus = false)}
>
  <canvas bind:this={canvas} style:width="{width}px" style:height="{height}px" aria-hidden="true"></canvas>
  {#if shown}
    <div class="tooltip" style:left="{tooltipLeft}px" style:top="{tooltipTop}px">
      <strong>{shown.data.id === null ? tb(shown.data.name) : shown.data.name}</strong>
      <span>{formatBytes(shown.value ?? 0)}{shown.data.kind === "dir" ? ` · ${t("folder")}` : ""}</span>
    </div>
  {/if}
  <ul class="sr-only">
    {#each tops as top, i (i)}
      <li id="treemap-item-{i}" role="option" aria-selected={i === focused}>
        {top.data.id === null ? tb(top.data.name) : top.data.name}, {formatBytes(top.value ?? 0)}{top.data.kind === "dir" ? `, ${t("folder")}` : ""}
      </li>
    {/each}
  </ul>
  {#if data && (data.children?.length ?? 0) === 0}
    <p class="empty muted">{t("Nothing to show here.")}</p>
  {/if}
</div>

<style>
  .treemap:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 6px;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    margin: 0;
    padding: 0;
  }

  .treemap {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 200px;
    overflow: hidden;
  }

  canvas {
    position: absolute;
    top: 0;
    left: 0;
    display: block;
  }

  .tooltip {
    position: absolute;
    max-width: 260px;
    padding: 6px 10px;
    border-radius: 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    box-shadow: var(--shadow);
    pointer-events: none;
    display: flex;
    flex-direction: column;
    font-size: 12px;
  }

  .tooltip strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    margin: 0;
  }
</style>
