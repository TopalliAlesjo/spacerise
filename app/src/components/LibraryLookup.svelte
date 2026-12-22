<script lang="ts">
  // The details of a DLL file the user picked from the quick actions.
  import { t } from "../lib/i18n.svelte";
  import LibraryDetails from "./LibraryDetails.svelte";

  let { path, onClose }: { path: string; onClose: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  let heading = $state<HTMLHeadingElement>();

  $effect(() => {
    dialog?.showModal();
    heading?.focus();
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="lookup-title">
  <div class="sheet">
    <h2 id="lookup-title" tabindex="-1" bind:this={heading}>{t("Who uses it?")}</h2>
    <LibraryDetails paths={[path]} />
    <div class="actions">
      <button class="btn primary" onclick={() => dialog?.close()}>{t("Close")}</button>
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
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

  h2:focus {
    outline: none;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
