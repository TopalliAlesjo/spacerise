<script lang="ts">
  import { t, th } from "../lib/i18n.svelte";
  // First-run welcome: what Spacerise promises, and (on macOS) the optional Full Disk Access step.
  import Icon from "./Icon.svelte";
  import * as api from "../lib/api";

  let { os, onDone }: { os: string; onDone: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  let heading = $state<HTMLHeadingElement>();
  let fda = $state<api.AccessStatus>("unknown");

  async function check() {
    fda = await api.fullDiskAccess().catch(() => "unknown" as api.AccessStatus);
  }

  $effect(() => {
    dialog?.showModal();
    // From the top: the first button is far below, and focusing it would scroll the welcome away.
    heading?.focus();
    check();
    // Coming back from System Settings: check again automatically.
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  });

  function finish() {
    dialog?.close();
    onDone();
  }

  const promises = [
    { icon: "shield", title: "100% offline", text: "No telemetry, no accounts, no network. Nothing about your files leaves this computer." },
    { icon: "trash", title: "Trash first, always previewed", text: "You see the exact list before anything happens, and files go to the trash so you can restore them." },
    { icon: "lock", title: "Hands off what matters", text: "System folders, other users, passwords and keychains, and your git work are never touched." },
  ];
</script>

<dialog bind:this={dialog} onclose={onDone} aria-labelledby="welcome-title">
  <div class="sheet">
    <div class="hero">
      <svg viewBox="0 0 64 64" aria-hidden="true">
        <rect x="6" y="36" width="14" height="22" rx="4" opacity="0.55" />
        <rect x="25" y="24" width="14" height="34" rx="4" opacity="0.8" />
        <rect x="44" y="8" width="14" height="50" rx="4" />
      </svg>
      <div>
        <h2 id="welcome-title" tabindex="-1" bind:this={heading}>{t("Welcome to Spacerise")}</h2>
        <p class="muted">{t("See what fills your disk. Free space without breaking anything.")}</p>
      </div>
    </div>

    <ul class="promises">
      {#each promises as p (p.title)}
        <li>
          <span class="icon"><Icon name={p.icon} size={20} /></span>
          <span><strong>{t(p.title)}</strong><br /><span class="muted">{t(p.text)}</span></span>
        </li>
      {/each}
    </ul>

    {#if os === "macos"}
      <section class="fda card">
        <div class="fda-head">
          <strong>{t("Optional: Full Disk Access")}</strong>
          {#if fda === "granted"}
            <span class="badge safe"><Icon name="check" size={12} /> {t("on")}</span>
          {:else}
            <span class="badge review">{t("off")}</span>
          {/if}
        </div>
        {#if fda === "granted"}
          <p class="muted">{t("Spacerise can see every folder. Sizes will be complete.")}</p>
        {:else}
          <p class="muted">
            {@html th("macOS hides some folders (Mail, Safari, the Trash, other apps' data) unless you allow it. Without it, Spacerise still works: those folders are not counted, and macOS may ask before Spacerise reads your Desktop, Documents or Downloads (click <strong>Allow</strong>).")}
          </p>
          <ol>
            <li>{t("Open System Settings › Privacy & Security › Full Disk Access.")}</li>
            <li>{@html th("Turn on <strong>Spacerise</strong> (or add it with <strong>+</strong> from Applications).")}</li>
            <li>{t("Come back here: the status updates by itself.")}</li>
          </ol>
          <div class="row">
            <button class="btn small primary" onclick={() => api.openFullDiskAccessSettings()}>{t("Open System Settings")}</button>
            <button class="btn small ghost" onclick={check}>{t("Check again")}</button>
          </div>
        {/if}
      </section>
    {/if}

    <div class="actions">
      <button class="btn primary" onclick={finish}>{t("Get started")}</button>
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: min(620px, calc(100vw - 48px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 16px;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-dialog);
  }

  dialog::backdrop {
    background: var(--backdrop);
  }

  .sheet {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 26px 28px 22px;
  }

  h2:focus {
    outline: none;
  }

  .hero {
    display: flex;
    gap: 14px;
    align-items: center;
  }

  .hero svg {
    width: 46px;
    height: 46px;
    fill: var(--accent);
    flex-shrink: 0;
  }

  .hero p {
    margin: 4px 0 0;
  }

  .promises {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .promises li {
    display: flex;
    gap: 12px;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex-shrink: 0;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .fda {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .fda-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .fda p {
    margin: 0;
  }

  ol {
    margin: 0;
    padding-left: 18px;
    font-size: 13px;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
