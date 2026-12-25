<script lang="ts">
  // Apps installed, updated, removed or grown, new startup programs, and folders that grew.
  import { t, tb } from "../lib/i18n.svelte";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import * as api from "../lib/api";
  import { openStartupPage, scanState, ui } from "../lib/app.svelte";
  import { CHANGE_ICONS, changes, changeText, lookForChanges, readChanges } from "../lib/changes.svelte";
  import { formatAgo, formatBytes, formatDate, formatSignedBytes, shortPath } from "../lib/format";

  let historyOff = $state(false);

  $effect(() => {
    readChanges();
    api
      .getSettings()
      .then((s) => (historyOff = !s.keepScanHistory))
      .catch(() => {});
  });

  const days = $derived.by(() => {
    const groups: { day: string; events: api.ChangeEvent[] }[] = [];
    for (const event of changes.recent?.events ?? []) {
      const day = formatDate(event.time);
      const last = groups.at(-1);
      if (last?.day === day) last.events.push(event);
      else groups.push({ day, events: [event] });
    }
    return groups;
  });

  const folders = $derived(scanState.summary?.changes?.grew.slice(0, 5) ?? []);
</script>

<div class="bar">
  <p class="muted">
    {#if changes.recent?.since}
      {t("Spacerise compares your apps each time it lists them, so a day is when it noticed. First look: {when}.", { when: formatAgo(changes.recent.since) })}
    {:else}
      {t("Spacerise compares your apps each time it lists them, so a day is when it noticed.")}
    {/if}
  </p>
  <button class="btn small" disabled={changes.looking || historyOff} onclick={lookForChanges}>{changes.looking ? t("Looking…") : t("Look now")}</button>
</div>

{#if changes.error}<p class="error" role="alert">{tb(changes.error)}</p>{/if}

{#if historyOff}
  <EmptyState icon="history" heading={t("Scan history is off")} body={t("Turn it on in Settings to see what changes on this computer. Everything stays on it.")} />
{:else if days.length > 0}
  {#each days as group (group.day)}
    <section class="card">
      <h2>{group.day}</h2>
      <ul>
        {#each group.events as event, i (i)}
          <li>
            <span class="icon"><Icon name={CHANGE_ICONS[event.kind]} size={15} /></span>
            <span class="name">{event.name}</span>
            {#if event.kind === "startsItself"}
              <button class="btn small ghost" onclick={openStartupPage}>{t("Manage…")}</button>
            {/if}
            <span class:strong={event.kind === "grew"} class="what">{changeText(event)}</span>
            <span class="muted size">{event.bytes > 0 && event.kind !== "grew" ? formatBytes(event.bytes) : ""}</span>
          </li>
        {/each}
      </ul>
    </section>
  {/each}
{:else if changes.recent}
  <EmptyState
    icon="check"
    heading={changes.recent.since ? t("Nothing new so far") : t("Nothing to compare with yet")}
    body={t("Apps you install, update or remove will show up here, with those that grow by 1 GB or more and programs that begin to start by themselves.")}
  />
{/if}

{#if folders.length > 0 && scanState.summary?.changes}
  <section class="card">
    <h2>{t("Folders that grew since the previous scan ({when})", { when: formatAgo(scanState.summary.changes.since) })}</h2>
    <ul>
      {#each folders as folder (folder.path)}
        <li>
          <span class="icon"><Icon name="folder" size={15} /></span>
          <span class="name mono" title={folder.path}>{shortPath(folder.path, ui.home)}</span>
          <span class="what strong">{formatSignedBytes(folder.after - folder.before)}</span>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    font-size: 13px;
  }

  p {
    margin: 0;
  }

  h2 {
    padding: 12px 16px 4px;
    font-size: 13px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0 0 6px;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 4px 16px;
  }

  .icon {
    display: flex;
    color: var(--text-muted);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .what {
    white-space: nowrap;
  }

  .size {
    min-width: 64px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .strong {
    font-weight: 600;
  }

  .error {
    color: var(--danger);
  }
</style>
