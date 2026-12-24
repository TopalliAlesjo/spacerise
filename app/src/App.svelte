<script lang="ts">
  import { t, tb } from "./lib/i18n.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Overview from "./views/Overview.svelte";
  import ScanView from "./views/ScanView.svelte";
  import Applications from "./views/Applications.svelte";
  import SmartClean from "./views/SmartClean.svelte";
  import History from "./views/History.svelte";
  import Files from "./views/Files.svelte";
  import Duplicates from "./views/Duplicates.svelte";
  import Memory from "./views/Memory.svelte";
  import Settings from "./views/Settings.svelte";
  import CleanPreview from "./components/CleanPreview.svelte";
  import Onboarding from "./components/Onboarding.svelte";
  import Palette from "./components/Palette.svelte";
  import LibraryLookup from "./components/LibraryLookup.svelte";
  import PageError from "./components/PageError.svelte";
  import PurgeQuestion from "./components/PurgeQuestion.svelte";
  import StopQuestion from "./components/StopQuestion.svelte";
  import { engineInfo, userFolders } from "./lib/api";
  import { cleanFinished, closePreview, notice, PAGES, preview, purging, restoreScan, reviewItems, reviewPaths, ui, type View } from "./lib/app.svelte";
  import { autoCheck } from "./lib/check.svelte";
  import { lookup } from "./lib/commands.svelte";
  import { keepFocus } from "./lib/focus";
  import { tasks } from "./lib/tasks.svelte";

  let onboarded = $state(localStorage.getItem("onboarded") === "1");

  function finishOnboarding() {
    localStorage.setItem("onboarded", "1");
    onboarded = true;
  }

  let paletteOpen = $state(false);
  let main = $state<HTMLElement>();

  function openPalette() {
    // Never over another dialog: a review or a question comes first.
    if (!document.querySelector("dialog[open]")) paletteOpen = true;
  }

  function paletteClosed(navigated: boolean) {
    paletteOpen = false;
    // On a new page the keyboard starts from its content; otherwise focus is already back.
    if (navigated) main?.focus();
  }

  /** Cmd/Ctrl+K opens quick actions, Cmd/Ctrl+1 to 9 the pages. */
  function onKeydown(e: KeyboardEvent) {
    const mod = ui.os === "macos" ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (!mod || e.altKey || e.shiftKey || e.defaultPrevented) return;
    if (e.key.toLowerCase() === "k") {
      e.preventDefault();
      openPalette();
      return;
    }
    const page = PAGES[Number(/^Digit([1-9])$/.exec(e.code)?.[1]) - 1];
    if (page && !document.querySelector("dialog[open]")) {
      e.preventDefault();
      ui.view = page.view;
    }
  }

  $effect(keepFocus);

  // Each page opens where it was left. The position is read before the old page goes away.
  const scrolled: Partial<Record<View, number>> = {};
  let shownView: View = ui.view;
  $effect.pre(() => {
    if (ui.view === shownView) return;
    if (main) scrolled[shownView] = main.scrollTop;
    shownView = ui.view;
  });
  $effect(() => {
    if (main) main.scrollTop = scrolled[ui.view] ?? 0;
  });

  // An error about something on one page means nothing on the next.
  $effect(() => {
    void ui.view;
    notice.error = "";
  });

  $effect(() => {
    engineInfo()
      .then((info) => {
        ui.os = info.os;
        ui.version = info.version;
      })
      .catch(() => {});
    const home = userFolders()
      .then((f) => (ui.home = f.home))
      .catch(() => {});
    const restored = restoreScan().catch(() => {});
    Promise.all([home, restored]).then(() => onboarded && autoCheck());
  });
</script>

<svelte:window onkeydown={onKeydown} />

<div class="shell">
  <Sidebar onQuickActions={openPalette} />
  <main bind:this={main} tabindex="-1">
    <!-- A page that fails must not take the others with it: without this, the old page would stay. -->
    {#key ui.view}
      <svelte:boundary onerror={(e) => console.error(e)}>
        {#if ui.view === "overview"}
          <Overview />
        {:else if ui.view === "scan"}
          <ScanView onRemove={(path) => reviewPaths([path])} />
        {:else if ui.view === "clean"}
          <SmartClean onReview={(items) => reviewItems(items.map((i) => i.id))} />
        {:else if ui.view === "apps"}
          <Applications />
        {:else if ui.view === "large"}
          <Files />
        {:else if ui.view === "duplicates"}
          <Duplicates />
        {:else if ui.view === "memory"}
          <Memory />
        {:else if ui.view === "history"}
          <History />
        {:else if ui.view === "settings"}
          <Settings />
        {/if}
        {#snippet failed(error, reset)}<PageError {error} retry={reset} />{/snippet}
      </svelte:boundary>
    {/key}
  </main>
  {#if preview.loading}
    <div class="toast card" role="status">{t("Checking items against the safety rules…")}</div>
  {/if}
  {#if notice.error && !preview.plan}
    <div class="toast card error" role="alert">
      {tb(notice.error)}
      <button class="btn small ghost" onclick={() => (notice.error = "")}>{t("Dismiss")}</button>
    </div>
  {/if}
  {#if !onboarded && ui.os}
    <Onboarding os={ui.os} onDone={finishOnboarding} />
  {/if}
  {#if paletteOpen}<Palette onClose={paletteClosed} />{/if}
  {#if preview.plan}
    <CleanPreview plan={preview.plan} onClose={closePreview} onDone={cleanFinished} />
  {/if}
  {#if lookup.path}<LibraryLookup path={lookup.path} onClose={() => (lookup.path = "")} />{/if}
  {#if purging.ask}<PurgeQuestion />{/if}
  {#if tasks.waiting}<StopQuestion />{/if}
</div>

<style>
  .shell {
    display: flex;
    height: 100%;
  }

  .toast {
    position: fixed;
    right: 20px;
    /* Above the selection bar some pages keep at the bottom. */
    bottom: 84px;
    max-width: calc(100vw - 260px);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
  }

  .toast.error {
    color: var(--danger);
  }

  main {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
  }

  main:focus {
    outline: none;
  }
</style>
