<script lang="ts" module>
  import type { View } from "../lib/app.svelte";

  export interface NavItem {
    view: View;
    label: string;
    icon: string;
  }
</script>

<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { ui, setTheme, type Theme } from "../lib/app.svelte";

  let { items }: { items: NavItem[] } = $props();

  const themes: { value: Theme; icon: string; label: string }[] = [
    { value: "system", icon: "monitor", label: "System theme" },
    { value: "light", icon: "sun", label: "Light theme" },
    { value: "dark", icon: "moon", label: "Dark theme" },
  ];
</script>

<nav>
  <div class="brand">
    <svg viewBox="0 0 64 64" aria-hidden="true">
      <rect x="6" y="36" width="14" height="22" rx="4" opacity="0.55" />
      <rect x="25" y="24" width="14" height="34" rx="4" opacity="0.8" />
      <rect x="44" y="8" width="14" height="50" rx="4" />
    </svg>
    <span>Spacerise</span>
  </div>

  <ul>
    {#each items as item (item.view)}
      <li>
        <button
          class:active={ui.view === item.view}
          aria-current={ui.view === item.view ? "page" : undefined}
          onclick={() => (ui.view = item.view)}
        >
          <Icon name={item.icon} />
          {t(item.label)}
        </button>
      </li>
    {/each}
  </ul>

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
    padding: 0 8px 20px;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .brand svg {
    width: 26px;
    height: 26px;
    fill: var(--accent);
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

  .footer {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 6px;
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
</style>
