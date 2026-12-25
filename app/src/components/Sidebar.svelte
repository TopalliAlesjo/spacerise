<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { NAV_GROUPS, PAGES, scanState, ui, setTheme, type Theme, type View } from "../lib/app.svelte";

  import { cleanState } from "../lib/clean.svelte";
  import { check } from "../lib/check.svelte";
  import { appsState } from "../lib/apps.svelte";
  import { duplicateFinder, emptyFinder, fileFinders } from "../lib/finders.svelte";

  let { onQuickActions }: { onQuickActions: () => void } = $props();

  const mod = $derived(ui.os === "macos" ? "⌘" : "Ctrl+");

  /** Pages with a search under way: it goes on while the user is on another page. */
  const working = $derived<Partial<Record<View, boolean>>>({
    overview: check.running,
    scan: scanState.status === "scanning",
    clean: cleanState.status === "running",
    apps: appsState.loading,
    large: fileFinders.large.state.running || fileFinders.old.state.running || fileFinders.screenshots.state.running || emptyFinder.state.running,
    duplicates: duplicateFinder.state.running,
  });

  const themes: { value: Theme; icon: string; label: string }[] = [
    { value: "system", icon: "monitor", label: "System theme" },
    { value: "light", icon: "sun", label: "Light theme" },
    { value: "dark", icon: "moon", label: "Dark theme" },
  ];
</script>

<nav aria-label={t("Pages")}>
  <div class="brand">
    <svg viewBox="0 0 64 64" aria-hidden="true">
      <rect x="6" y="36" width="14" height="22" rx="4" opacity="0.55" />
      <rect x="25" y="24" width="14" height="34" rx="4" opacity="0.8" />
      <rect x="44" y="8" width="14" height="50" rx="4" />
    </svg>
    <span>Spacerise</span>
  </div>

  <button class="quick" onclick={onQuickActions} aria-haspopup="dialog" aria-keyshortcuts={ui.os === "macos" ? "Meta+K" : "Control+K"}>
    <Icon name="search" size={15} />
    <span>{t("Quick actions")}</span>
    <kbd aria-hidden="true">{mod}K</kbd>
  </button>

  <div class="pages">
    {#each NAV_GROUPS as group, g (group.label)}
      {#if group.label}<h2 id="nav-{g}">{t(group.label)}</h2>{/if}
      <ul aria-labelledby={group.label ? `nav-${g}` : undefined}>
        {#each group.items as item (item.view)}
          {@const number = PAGES.findIndex((p) => p.view === item.view) + 1}
          <li>
            <button
              class:active={ui.view === item.view}
              aria-current={ui.view === item.view ? "page" : undefined}
              aria-keyshortcuts={ui.os === "macos" ? `Meta+${number}` : `Control+${number}`}
              title="{t(item.label)} ({mod}{number})"
              onclick={() => (ui.view = item.view)}
            >
              <Icon name={item.icon} />
              {t(item.label)}
              {#if working[item.view]}<span class="working" role="img" aria-label={t("in progress")}></span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/each}
  </div>

  <div class="footer">
    <div class="themes" role="group" aria-label={t("Theme")}>
      {#each themes as theme (theme.value)}
        <button
          class:active={ui.theme === theme.value}
          aria-pressed={ui.theme === theme.value}
          title={t(theme.label)}
          aria-label={t(theme.label)}
          onclick={() => setTheme(theme.value)}
        >
          <Icon name={theme.icon} size={16} />
        </button>
      {/each}
    </div>
    <p class="offline"><Icon name="shield" size={14} /> {t("100% offline · no telemetry")}</p>
    {#if ui.version}<p class="version">v{ui.version}</p>{/if}
  </div>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    width: 220px;
    flex-shrink: 0;
    padding: 18px 12px 14px;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 8px 14px;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .brand svg {
    width: 26px;
    height: 26px;
    fill: var(--accent);
  }

  .quick {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 2px 10px;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
    color: var(--text-muted);
    font-size: 13px;
    text-align: left;
  }

  .quick:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .quick span {
    flex: 1;
  }

  kbd {
    font: inherit;
    font-size: 11px;
  }

  /* Scrolls by itself if the window is too short, so the footer never covers a page. */
  .pages {
    flex: 1;
    min-height: 0;
    margin: 0 -4px;
    padding: 2px 4px;
    overflow-y: auto;
  }

  .pages h2 {
    padding: 12px 10px 4px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--text-muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  li button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font-weight: 500;
    text-align: left;
  }

  li button:hover {
    background: var(--surface-2);
    color: var(--text);
  }

  li button.active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .working {
    width: 12px;
    height: 12px;
    margin-left: auto;
    flex-shrink: 0;
    border-radius: 50%;
    border: 2px solid var(--accent-soft);
    border-top-color: var(--accent);
    animation: turn 0.9s linear infinite;
  }

  li button.active .working {
    border-color: var(--surface);
    border-top-color: var(--accent);
  }

  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .working {
      animation-duration: 3s;
    }
  }

  .footer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 6px 0;
  }

  .themes {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--surface-2);
    width: fit-content;
  }

  .themes button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 26px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-muted);
  }

  .themes button.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  .offline {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: 12px;
    color: var(--safe);
  }

  .version {
    margin: 0;
    font-size: 11px;
    color: var(--text-muted);
  }

  /* Short windows (the smallest is 520px high): everything still fits without scrolling. */
  @media (max-height: 660px) {
    nav {
      padding: 12px 12px 10px;
    }

    .brand {
      padding-bottom: 10px;
    }

    .quick {
      margin-bottom: 4px;
      padding-block: 4px;
    }

    .pages h2 {
      padding: 6px 10px 2px;
    }

    ul {
      gap: 0;
    }

    li button {
      padding-block: 4px;
    }

    .footer {
      gap: 4px;
      padding-top: 6px;
    }

    .version {
      display: none;
    }
  }
</style>
