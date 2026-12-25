<script lang="ts">
  // Asked before what a clean moved to the Trash is deleted for good.
  import Icon from "./Icon.svelte";
  import { t, tn } from "../lib/i18n.svelte";
  import { purgeClean, purging } from "../lib/app.svelte";
  import { formatBytes, formatCount } from "../lib/format";
  import { tasks } from "../lib/tasks.svelte";

  let dialog = $state<HTMLDialogElement>();
  let cancel = $state<HTMLButtonElement>();
  let sure = false;

  $effect(() => {
    dialog?.showModal();
    // Not the button that deletes: a stray Enter must change nothing.
    cancel?.focus();
  });

  function close() {
    const clean = purging.ask;
    purging.ask = null;
    if (sure && clean) purgeClean(clean.id);
  }

  function confirm() {
    sure = true;
    dialog?.close();
  }
</script>

{#if purging.ask}
  <dialog bind:this={dialog} onclose={close} aria-labelledby="purge-title" aria-describedby="purge-text">
    <div class="sheet">
      <h2 id="purge-title">{t("Free {size} now?", { size: formatBytes(purging.ask.size) })}</h2>
      <p id="purge-text">
        {tn(
          purging.ask.count,
          "{count} item of this clean is deleted for good: you cannot put it back any more. Everything else in the Trash stays there.",
          "{count} items of this clean are deleted for good: you cannot put them back any more. Everything else in the Trash stays there.",
          { count: formatCount(purging.ask.count) },
        )}
      </p>
      {#if tasks.running}
        <p class="warn"><Icon name="alert" size={14} /> {tasks.running === "scan" ? t("A scan is running. Going on here stops it.") : t("A search is running. Going on here stops it.")}</p>
      {/if}
      <div class="actions">
        <button class="btn" bind:this={cancel} onclick={() => dialog?.close()}>{t("Cancel")}</button>
        <button class="btn danger" onclick={confirm}>{t("Delete permanently")}</button>
      </div>
    </div>
  </dialog>
{/if}

<style>
  dialog {
    width: min(460px, calc(100vw - 48px));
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

  .warn {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--review-soft);
    color: var(--review);
    font-size: 13px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
