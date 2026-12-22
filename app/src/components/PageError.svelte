<script lang="ts">
  // Shown in place of a page that could not be drawn. The other pages go on working.
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { ui } from "../lib/app.svelte";

  let { error, retry }: { error: unknown; retry: () => void } = $props();

  const details = $derived(`Spacerise ${ui.version} · ${ui.os} · ${ui.view}\n${error instanceof Error ? error.message : String(error)}`);
</script>

<section role="alert">
  <div class="card">
    <span class="icon"><Icon name="alert" size={28} /></span>
    <h1>{t("This page could not be shown")}</h1>
    <p class="muted">{t("Your files are not affected, and the other pages still work.")}</p>
    <button class="btn primary" onclick={retry}>{t("Try again")}</button>
    <details>
      <summary class="muted">{t("Technical details")}</summary>
      <pre>{details}</pre>
    </details>
  </div>
</section>

<style>
  section {
    padding: 28px 32px;
    max-width: 1000px;
  }

  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 36px 24px;
    text-align: center;
  }

  .icon {
    color: var(--review);
  }

  h1 {
    font-size: 20px;
  }

  p {
    margin: 0;
  }

  details {
    max-width: 100%;
    font-size: 12px;
  }

  pre {
    margin: 8px 0 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    text-align: left;
    user-select: text;
  }
</style>
