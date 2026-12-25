<script lang="ts">
  // Asked before a new scan or search, or an undo, stops the one that is running.
  import { t } from "../lib/i18n.svelte";
  import { tasks } from "../lib/tasks.svelte";

  let dialog = $state<HTMLDialogElement>();
  let start = false;
  // Kept: closing clears the question while the dialog is still on screen.
  const undo = tasks.waiting?.kind === "undo";

  $effect(() => {
    dialog?.showModal();
  });

  function close() {
    const waiting = tasks.waiting;
    tasks.waiting = null;
    if (start && !tasks.changing) waiting?.start();
  }

  function confirm() {
    start = true;
    dialog?.close();
  }
</script>

<dialog bind:this={dialog} onclose={close} aria-labelledby="stop-title" aria-describedby="stop-text">
  <div class="sheet">
    <h2 id="stop-title">{tasks.changing ? t("Wait a moment") : undo ? t("Undo this clean?") : t("Start this search?")}</h2>
    <p id="stop-text" role="status">
      {#if undo}
        {#if tasks.changing === "clean"}
          {t("A clean is running. Undo this one when it ends.")}
        {:else if tasks.changing === "restore"}
          {t("Items are being put back. Undo this clean when that ends.")}
        {:else if tasks.changing === "purge"}
          {t("Space is being freed. Undo this clean when that ends.")}
        {:else if tasks.running === "scan"}
          {t("A scan is running. Undoing this clean stops it.")}
        {:else if tasks.running}
          {t("A search is running. Undoing this clean stops it.")}
        {:else}
          {t("Nothing else is running any more: you can undo.")}
        {/if}
      {:else if tasks.changing === "clean"}
        {t("A clean is running. Start this search when it ends.")}
      {:else if tasks.changing === "restore"}
        {t("Items are being put back. Start this search when it ends.")}
      {:else if tasks.changing === "purge"}
        {t("Space is being freed. Start this search when it ends.")}
      {:else if tasks.running === "scan"}
        {t("A scan is running. Starting this search stops it.")}
      {:else if tasks.running === "analysis"}
        {t("The Smart Clean analysis is running. Starting this search stops it.")}
      {:else if tasks.running === "apps"}
        {t("Spacerise is measuring your applications. Starting this search stops it.")}
      {:else if tasks.running}
        {t("Another search is running. Starting this one stops it.")}
      {:else}
        {t("Nothing else is running any more: you can start.")}
      {/if}
    </p>
    <div class="actions">
      <button class="btn" onclick={() => dialog?.close()}>{tasks.changing ? t("Close") : tasks.running ? t("Let it finish") : t("Cancel")}</button>
      {#if !tasks.changing}
        <button class="btn primary" onclick={confirm}>{undo ? (tasks.running ? t("Stop it and undo") : t("Undo clean")) : tasks.running ? t("Stop it and start") : t("Start")}</button>
      {/if}
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: min(440px, calc(100vw - 48px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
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
    gap: 14px;
    padding: 22px 24px;
  }

  p {
    margin: 0;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
