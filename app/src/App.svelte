<script lang="ts">
  import { t, tb } from "./lib/i18n.svelte";
  import Sidebar, { type NavItem } from "./components/Sidebar.svelte";
  import Overview from "./views/Overview.svelte";
  import ScanView from "./views/ScanView.svelte";
  import SmartClean from "./views/SmartClean.svelte";
  import History from "./views/History.svelte";
  import Files from "./views/Files.svelte";
  import Duplicates from "./views/Duplicates.svelte";
  import Memory from "./views/Memory.svelte";
  import Settings from "./views/Settings.svelte";
  import CleanPreview from "./components/CleanPreview.svelte";
  import Onboarding from "./components/Onboarding.svelte";
  import { engineInfo, userFolders } from "./lib/api";
  import { cleanFinished, closePreview, notice, preview, restoreScan, reviewItems, reviewPaths, ui } from "./lib/app.svelte";

  const items: NavItem[] = [
    { view: "overview", label: "Overview", icon: "disk" },
    { view: "scan", label: "Space map", icon: "scan" },
    { view: "clean", label: "Smart Clean", icon: "sparkles" },
    { view: "large", label: "Large & old files", icon: "file" },
    { view: "duplicates", label: "Duplicates", icon: "copy" },
    { view: "memory", label: "Memory", icon: "memory" },
    { view: "history", label: "History", icon: "history" },
    { view: "settings", label: "Settings", icon: "settings" },
  ];

  let onboarded = $state(localStorage.getItem("onboarded") === "1");

  function finishOnboarding() {
    localStorage.setItem("onboarded", "1");
    onboarded = true;
  }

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
    userFolders()
      .then((f) => (ui.home = f.home))
      .catch(() => {});
    restoreScan().catch(() => {});
  });
</script>

<div class="shell">
  <Sidebar {items} />
  <main>
    {#if ui.view === "overview"}
      <Overview />
    {:else if ui.view === "scan"}
      <ScanView onRemove={(path) => reviewPaths([path])} />
    {:else if ui.view === "clean"}
      <SmartClean onReview={(items) => reviewItems(items.map((i) => i.id))} />
    {:else if ui.view === "large"}
      <Files />
    {:else if ui.view === "duplicates"}
      <Duplicates />
    {:else if ui.view === "memory"}
      <Memory />
    {:else if ui.view === "history"}
      {#key preview.cleans}<History />{/key}
    {:else if ui.view === "settings"}
      <Settings />
    {/if}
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
  {#if preview.plan}
    <CleanPreview plan={preview.plan} onClose={closePreview} onDone={cleanFinished} />
  {/if}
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
</style>
