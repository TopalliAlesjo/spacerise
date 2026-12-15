<script lang="ts">
  import { t, th } from "../lib/i18n.svelte";
  // One-line notice when Full Disk Access is off (macOS). Expandable steps, dismissible.
  import Icon from "./Icon.svelte";
  import { openFullDiskAccessSettings, fullDiskAccess, type AccessStatus } from "../lib/api";

  let { status = $bindable() }: { status: AccessStatus } = $props();
  let showSteps = $state(false);
  let dismissed = $state(localStorage.getItem("fdaDismissed") === "1");

  async function recheck() {
    status = await fullDiskAccess();
  }

  function dismiss() {
    localStorage.setItem("fdaDismissed", "1");
    dismissed = true;
  }

  // Coming back from System Settings: check again automatically.
  $effect(() => {
    if (status !== "denied") return;
    window.addEventListener("focus", recheck);
    return () => window.removeEventListener("focus", recheck);
  });
</script>

{#if status === "denied" && !dismissed}
  <div class="banner" role="status">
    <div class="line">
      <Icon name="lock" size={16} />
      <span class="text">
        <strong>{t("Full Disk Access is off.")}</strong>
        <span class="muted">{t("Some folders (Mail, Safari, the Trash) are not counted.")}</span>
      </span>
      <button class="btn small" onclick={() => openFullDiskAccessSettings()}>{t("Turn on…")}</button>
      <button class="btn small ghost" onclick={() => (showSteps = !showSteps)} aria-expanded={showSteps}>
        {showSteps ? t("Hide") : t("How?")}
      </button>
      <button class="btn small ghost close" onclick={dismiss} aria-label={t("Dismiss")}>
        <Icon name="x" size={14} />
      </button>
    </div>
    {#if showSteps}
      <ol>
        <li>{@html th("Click <em>Turn on…</em> to open System Settings › Privacy & Security › Full Disk Access.")}</li>
        <li>{@html th("Turn on <strong>Spacerise</strong>. If it is not listed, click <strong>+</strong> and choose it in Applications.")}</li>
        <li>{t("Come back here: this notice updates by itself. Spacerise only reads sizes and never changes anything without asking.")}</li>
      </ol>
    {/if}
  </div>
{/if}

<style>
  .banner {
    padding: 8px 10px 8px 14px;
    border: 1px solid color-mix(in srgb, var(--review) 45%, transparent);
    border-radius: var(--radius);
    background: var(--review-soft);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--review);
  }

  .text {
    flex: 1;
    min-width: 0;
    color: var(--text);
    font-size: 13px;
  }

  .close {
    padding: 4px;
  }

  ol {
    margin: 8px 0 2px 26px;
    padding-left: 18px;
    font-size: 13px;
  }
</style>
