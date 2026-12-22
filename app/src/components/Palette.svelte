<script lang="ts">
  // Quick actions (Cmd/Ctrl+K): type to find a page or an action. A combobox with a list:
  // focus stays in the text box and the arrows move the active option.
  import { tick } from "svelte";
  import { t, tn } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { PAGES, ui } from "../lib/app.svelte";
  import { commands, searchCommands, type Command } from "../lib/commands.svelte";
  import { formatCount } from "../lib/format";

  let { onClose }: { onClose: (navigated: boolean) => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  let input = $state<HTMLInputElement>();
  let query = $state("");
  let active = $state(0);
  let chosen: Command | null = null;

  const all = commands();
  const found = $derived(searchCommands(all, query));
  const mod = $derived(ui.os === "macos" ? "⌘" : "Ctrl+");

  $effect(() => {
    dialog?.showModal();
    input?.focus();
  });

  function move(to: number) {
    if (found.length === 0) return;
    active = (to + found.length) % found.length;
    tick().then(() => document.getElementById(`quick-${found[active]?.id}`)?.scrollIntoView({ block: "nearest" }));
  }

  function choose(command: Command | undefined) {
    if (!command) return;
    chosen = command;
    dialog?.close();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === "ArrowDown") move(active + 1);
    else if (e.key === "ArrowUp") move(active - 1);
    else if (e.key === "PageDown") move(Math.min(found.length - 1, active + 6));
    else if (e.key === "PageUp") move(Math.max(0, active - 6));
    else if (e.key === "Enter") choose(found[active]);
    else return;
    e.preventDefault();
  }

  /** The dialog gives focus back by itself; only then the action runs, so it can move it. */
  function onClosed() {
    const before = ui.view;
    const command = chosen;
    command?.run();
    onClose(command !== null && ui.view !== before);
  }
</script>

<dialog
  bind:this={dialog}
  onclose={onClosed}
  onclick={(e) => {
    if (e.target === dialog) dialog?.close();
  }}
  aria-label={t("Quick actions")}
>
  <div class="box">
    <div class="field">
      <Icon name="search" size={16} />
      <input
        bind:this={input}
        bind:value={query}
        type="text"
        role="combobox"
        aria-expanded={found.length > 0}
        aria-controls="quick-list"
        aria-autocomplete="list"
        aria-activedescendant={found[active] ? `quick-${found[active].id}` : undefined}
        aria-label={t("Search pages and actions")}
        placeholder={t("Search pages and actions")}
        autocomplete="off"
        spellcheck="false"
        oninput={() => (active = 0)}
        onkeydown={onKeydown}
      />
    </div>
    <div id="quick-list" class="list" role="listbox" aria-label={t("Quick actions")}>
      {#each found as command, i (command.id)}
        <!-- The keyboard is handled by the text box, which keeps the focus. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id="quick-{command.id}"
          class="option"
          class:active={i === active}
          role="option"
          tabindex="-1"
          aria-selected={i === active}
          onpointermove={() => (active = i)}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => choose(command)}
        >
          <Icon name={command.icon} size={16} />
          <span class="label">{t(command.label)}</span>
          {#if command.page}<kbd aria-hidden="true">{mod}{PAGES.findIndex((p) => p.view === command.page) + 1}</kbd>{/if}
        </div>
      {/each}
    </div>
    {#if found.length === 0}<p class="muted none">{t("Nothing matches “{query}”.", { query: query.trim() })}</p>{/if}
    <span class="sr-only" aria-live="polite">{query ? tn(found.length, "{count} match", "{count} matches", { count: formatCount(found.length) }) : ""}</span>
  </div>
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 48px));
    margin-top: min(90px, 10vh);
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-dialog);
    overflow: hidden;
  }

  dialog::backdrop {
    background: var(--backdrop);
  }

  .field {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    border-bottom: 1px solid var(--border);
    color: var(--text-muted);
  }

  .field input,
  .field input:hover,
  .field input:focus {
    flex: 1;
    min-width: 0;
    padding: 8px 0;
    border: 0;
    box-shadow: none;
    background: none;
    font-size: 15px;
  }

  .list {
    max-height: min(380px, calc(80vh - 90px));
    padding: 6px;
    overflow-y: auto;
  }

  .list:empty {
    display: none;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    color: var(--text-muted);
    cursor: pointer;
  }

  .option.active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .label {
    flex: 1;
    color: var(--text);
  }

  .active .label {
    color: inherit;
    font-weight: 500;
  }

  kbd {
    font: inherit;
    font-size: 12px;
  }

  .none {
    margin: 0;
    padding: 18px 16px;
    overflow-wrap: anywhere;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
</style>
