<script lang="ts" module>
  // Simple stroke icons (24x24 grid), drawn for Spacerise.
  const PATHS: Record<string, string> = {
    disk: "M4 7h16v10H4z M4 13h16 M7 16h.01",
    scan: "M4 4h7v7H4z M13 4h7v4h-7z M13 10h7v10h-7z M4 13h7v7H4z",
    sparkles: "M12 3l1.8 4.6L18 9l-4.2 1.4L12 15l-1.8-4.6L6 9l4.2-1.4z M19 15l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z",
    file: "M7 3h7l5 5v13H7z M14 3v5h5",
    copy: "M9 9h11v11H9z M5 15V4h11",
    history: "M3 12a9 9 0 1 0 3-6.7 M3 4v5h5 M12 7v5l3 3",
    folder: "M3 6h6l2 2h10v11H3z",
    sun: "M12 4V2 M12 22v-2 M4 12H2 M22 12h-2 M5.6 5.6 4.2 4.2 M19.8 19.8l-1.4-1.4 M5.6 18.4l-1.4 1.4 M19.8 4.2l-1.4 1.4 M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
    moon: "M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z",
    monitor: "M3 4h18v12H3z M8 20h8 M12 16v4",
    up: "M12 19V5 M5 12l7-7 7 7",
    reveal: "M14 3h7v7 M21 3l-9 9 M19 14v7H3V5h7",
    lock: "M6 11h12v10H6z M8 11V7a4 4 0 0 1 8 0v4",
    cloud: "M7 18h10a4 4 0 0 0 .5-8A6 6 0 0 0 6 9.5 4.3 4.3 0 0 0 7 18z",
    check: "M5 12l5 5L20 7",
    x: "M6 6l12 12 M18 6 6 18",
    alert: "M12 3l10 18H2z M12 10v5 M12 18h.01",
    trash: "M4 7h16 M9 7V4h6v3 M6 7l1 14h10l1-14",
    shield: "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z",
    plus: "M12 5v14 M5 12h14",
    settings: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M19 12a7 7 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 0 0-2-1.2L14 3h-4l-.5 2.6a7 7 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6A7 7 0 0 0 5 12c0 .4 0 .8.1 1.2l-2 1.6 2 3.4 2.4-1a7 7 0 0 0 2 1.2L10 21h4l.5-2.6a7 7 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2z",
    search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M21 21l-5-5",
    apps: "M4 4h6v6H4z M14 4h6v6h-6z M4 14h6v6H4z M17 14v6 M14 17h6",
    undo: "M9 7L4 12l5 5 M4 12h10a6 6 0 0 1 6 6v1",
    chevron: "M9 6l6 6-6 6",
    export: "M12 3v12 M7 10l5 5 5-5 M4 20h16",
    question: "M9 9a3 3 0 1 1 4.5 2.6c-.9.5-1.5 1.1-1.5 2.4 M12 17.5h.01 M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z",
    image: "M4 5h16v14H4z M4 16l5-5 4 4 3-3 4 4 M15 9h.01",
    trend: "M3 17l6-6 4 4 8-8 M15 7h6v6",
    memory: "M6 6h12v12H6z M9 9h6v6H9z M9 2v4 M15 2v4 M9 18v4 M15 18v4 M2 9h4 M2 15h4 M18 9h4 M18 15h4",
  };
</script>

<script lang="ts">
  let { name, size = 18 }: { name: string; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={PATHS[name] ?? ""} />
</svg>

<style>
  svg {
    flex-shrink: 0;
  }
</style>
