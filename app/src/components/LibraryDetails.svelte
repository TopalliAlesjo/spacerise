<script lang="ts">
  // "Who uses it?": what a DLL says about itself and which programs load it. Information
  // only: nothing here offers, or suggests, removing the file.
  import { t, tb } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import * as api from "../lib/api";
  import { ui } from "../lib/app.svelte";
  import { baseName, formatBytes, formatDate, shortPath } from "../lib/format";

  let { paths, id }: { paths: string[]; id?: string } = $props();

  type Loaded = { path: string; info?: api.LibraryInfo; error?: string };
  let loaded = $state<Loaded[]>([]);

  $effect(() => {
    let current = true;
    loaded = paths.map((path) => ({ path }));
    paths.forEach((path, i) => {
      api
        .inspectLibrary(path)
        .then((info) => current && (loaded[i] = { path, info }))
        .catch((e) => current && (loaded[i] = { path, error: api.errorMessage(e) }));
    });
    return () => (current = false);
  });

  const SIGNED_LABEL: Record<api.LibraryInfo["signed"], string> = {
    embedded: "Has a signature (not checked)",
    none: "No signature inside the file",
    unknown: "Unknown",
  };

  function guidance(info: api.LibraryInfo): string {
    switch (info.hint) {
      case "system":
        return t("It is part of the system: leave it where it is.");
      case "installedApp":
        return info.ownerApp
          ? t("It belongs to {app}, which is installed and may not work without it: leave it where it is.", { app: info.ownerApp })
          : t("It belongs to an installed app, which may not work without it: leave it where it is.");
      case "development":
        return t("It is part of a development project: open that project to see what it is for.");
      default:
        return t("Spacerise could not tell which program needs it: leave it where it is, and use the company and folder to find out more.");
    }
  }

  function rows(info: api.LibraryInfo): [string, string][] {
    const all: [string, string | null][] = [
      [t("Description"), info.description],
      [t("Used by"), info.usedByChecked ? info.usedBy.join(", ") || t("No program next to it names it") : null],
      [t("Belongs to"), info.ownerApp],
      [t("Company"), info.company],
      [t("Product"), info.product],
      [t("Version"), info.version],
      [t("Original name"), info.originalName && info.originalName.toLowerCase() !== baseName(info.path).toLowerCase() ? info.originalName : null],
      [t("Built for"), info.architecture],
      [t("Signature"), t(SIGNED_LABEL[info.signed])],
      [t("Size"), formatBytes(info.size)],
      [t("Modified"), info.modified === null ? null : formatDate(info.modified)],
      [t("Folder"), shortPath(info.path.slice(0, Math.max(1, info.path.length - baseName(info.path).length - 1)), ui.home)],
    ];
    return all.filter((r): r is [string, string] => !!r[1]);
  }
</script>

<div class="details" {id}>
  {#each loaded as item (item.path)}
    <section aria-label={baseName(item.path)} aria-busy={!item.info && !item.error}>
      <strong class="mono name">{baseName(item.path)}</strong>
      {#if item.info}
        <p class="guide"><Icon name="lock" size={13} /> <span>{guidance(item.info)}</span></p>
        <dl>
          {#each rows(item.info) as [name, value] (name)}
            <dt>{name}</dt>
            <dd>{value}</dd>
          {/each}
        </dl>
      {:else if item.error}
        <p class="muted" role="status">{t("Could not read this file: {error}", { error: tb(item.error) })}</p>
      {:else}
        <p class="muted" role="status">{t("Reading the file…")}</p>
      {/if}
    </section>
  {/each}
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 4px 0;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
    font-size: 12.5px;
    cursor: default;
  }

  section + section {
    border-top: 1px solid var(--border);
    padding-top: 10px;
  }

  p {
    margin: 4px 0;
  }

  .name {
    overflow-wrap: anywhere;
  }

  .guide {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .guide :global(svg) {
    position: relative;
    top: 2px;
    color: var(--text-muted);
  }

  dl {
    display: grid;
    grid-template-columns: minmax(90px, max-content) minmax(0, 1fr);
    gap: 2px 14px;
    margin: 6px 0 0;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
