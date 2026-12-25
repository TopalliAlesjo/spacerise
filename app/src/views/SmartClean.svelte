<script lang="ts">
  import { ruleText, t, th, tn, tb } from "../lib/i18n.svelte";
  import { SvelteSet } from "svelte/reactivity";
  import EmptyState from "../components/EmptyState.svelte";
  import Icon from "../components/Icon.svelte";
  import PageStatus from "../components/PageStatus.svelte";
  import VerifyList from "../components/VerifyList.svelte";
  import * as api from "../lib/api";
  import { formatBytes, formatCount, formatDuration, shortPath } from "../lib/format";
  import { preview, ui } from "../lib/app.svelte";
  import { cancelAnalysis, cleanState, runAnalysis, selectedItems } from "../lib/clean.svelte";

  let { onReview }: { onReview?: (items: api.CleanItem[]) => void } = $props();

  const open = new SvelteSet<string>();

  // An analysis that has made no progress for a few seconds is usually waiting on a macOS prompt.
  let now = $state(Date.now());
  let lastChange = $state(Date.now());
  $effect(() => {
    void cleanState.progress;
    lastChange = Date.now();
  });
  $effect(() => {
    if (cleanState.status !== "running") return;
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });
  const waitingOnOs = $derived(ui.os === "macos" && cleanState.status === "running" && now - lastChange > 4000);

  const categories = $derived.by(() => {
    const analysis = cleanState.analysis;
    if (!analysis) return [];
    const order = Object.keys(api.CATEGORY_LABELS) as api.Category[];
    return order
      .map((category) => {
        const findings = analysis.findings
          .filter((f) => f.rule.category === category && (f.items.length > 0 || f.error))
          .sort((a, b) => b.size - a.size);
        return { category, findings, size: findings.reduce((s, f) => s + f.size, 0) };
      })
      .filter((c) => c.findings.length > 0);
  });

  type Group = (typeof categories)[number];

  /** What only people who program have: last, and closed, so that it does not bury the rest. */
  const DEVELOPER: api.Category[] = ["dev-artifacts", "package-cache", "docker"];
  const everyday = $derived(categories.filter((c) => !DEVELOPER.includes(c.category)));
  const developer = $derived(categories.filter((c) => DEVELOPER.includes(c.category)));
  let devOpen = $state<boolean | null>(null);
  const showDeveloper = $derived(devOpen ?? everyday.length === 0);
  const developerSums = $derived.by(() => {
    const chosen = developer.flatMap((g) => g.findings.flatMap((f) => f.items)).filter((i) => cleanState.selected.has(i.id));
    return {
      size: developer.reduce((s, g) => s + g.size, 0),
      selected: chosen.length,
      selectedSize: chosen.reduce((s, i) => s + i.size, 0),
    };
  });

  /** DLL files found by any rule: listed in their own group, never selectable. */
  const toVerify = $derived((cleanState.analysis?.findings ?? []).flatMap((f) => f.toVerify).sort((a, b) => b.size - a.size));
  let showVerify = $state(false);

  const selection = $derived.by(() => {
    void cleanState.selected.size;
    const items = selectedItems();
    return { count: items.length, size: items.reduce((s, i) => s + i.size, 0), items };
  });

  function findingState(finding: api.Finding): "all" | "some" | "none" {
    const n = finding.items.filter((i) => cleanState.selected.has(i.id)).length;
    return n === 0 ? "none" : n === finding.items.length ? "all" : "some";
  }

  function toggleFinding(finding: api.Finding) {
    const select = findingState(finding) !== "all";
    for (const item of finding.items) {
      if (select) cleanState.selected.add(item.id);
      else cleanState.selected.delete(item.id);
    }
  }

  function toggleItem(item: api.CleanItem) {
    if (cleanState.selected.has(item.id)) cleanState.selected.delete(item.id);
    else cleanState.selected.add(item.id);
  }

  function toggleOpen(id: string) {
    if (open.has(id)) open.delete(id);
    else open.add(id);
  }

  function itemLabel(item: api.CleanItem): string {
    return item.action.type === "delete" ? shortPath(item.label, ui.home) : tb(item.label);
  }

  const RISK_LABEL: Record<api.Risk, string> = { safe: "Safe", review: "Review", caution: "Caution" };
</script>

<section class="page">
  <header>
    <div>
      <h1>{t("Smart Clean")}</h1>
      <p class="muted">{t("Only items marked Safe are selected for you.")}</p>
    </div>
    {#if cleanState.status !== "idle"}
      {@const running = cleanState.status === "running"}
      <!-- One button for both, so that the keyboard stays on it. -->
      <button class="btn" onclick={() => (running ? cancelAnalysis() : runAnalysis())}>
        {#if !running}<Icon name="sparkles" size={16} />{/if}
        {running ? t("Cancel") : t("Analyze again")}
      </button>
    {/if}
  </header>

  <PageStatus
    running={cleanState.status === "running"}
    start={t("Looking for what can be cleaned…")}
    end={cleanState.status !== "done" || !cleanState.analysis ? "" : categories.length === 0 ? t("Nothing to clean right now") : t("{size} found", { size: formatBytes(cleanState.analysis.total) })}
  />

  {#if cleanState.status === "running"}
    <div class="card running">
      <div class="spinner" aria-hidden="true"></div>
      <div>
        <strong>{cleanState.progress ? tb(cleanState.progress.step) : t("Starting")}…</strong>
        {#if waitingOnOs}
          <p class="hint">
            {@html th("macOS may be asking for permission to read a folder. Click <strong>Allow</strong>; otherwise that folder is skipped.")}
          </p>
        {/if}
        <p class="muted">
          {#if cleanState.progress && cleanState.progress.folders > 0}
            {tn(cleanState.progress.folders, "{count} folder searched", "{count} folders searched", { count: formatCount(cleanState.progress.folders) })}
          {:else if cleanState.progress}
            {t("Step {done} of {total}", { done: Math.min(cleanState.progress.done + 1, cleanState.progress.total), total: cleanState.progress.total })}
          {/if}
        </p>
      </div>
    </div>
  {:else if cleanState.status === "error"}
    <div class="card running"><Icon name="alert" /> <span role="alert">{tb(cleanState.error)}</span></div>
  {:else if cleanState.status === "idle"}
    <div class="card empty">
      <span class="empty-icon"><Icon name="sparkles" size={28} /></span>
      <h2>{t("Find what you can safely remove")}</h2>
      <p class="muted">
        {t("Spacerise looks for caches, temporary files and leftovers of removed apps, and only reads sizes. Nothing is deleted until you review the list and confirm.")}
      </p>
      <button class="btn primary big" onclick={runAnalysis}><Icon name="sparkles" size={16} /> {t("Analyze")}</button>
      <ul class="muted legend">
        <li><span class="badge safe">{t("Safe")}</span> {t("recreated automatically · selected for you")}</li>
        <li><span class="badge review">{t("Review")}</span> {t("usually fine, but check first")}</li>
        <li><span class="badge caution">{t("Caution")}</span> {t("may lose data or is permanent · never selected for you")}</li>
      </ul>
    </div>
  {/if}

  {#if cleanState.analysis && cleanState.status !== "running"}
    <p class="summary">
      {@html th("Found <strong>{size}</strong> in {time}.", { size: formatBytes(cleanState.analysis.total), time: formatDuration(cleanState.analysis.durationMs) })}
    </p>
    {#if categories.length === 0}
      <EmptyState icon="check" heading={t("Nothing to clean right now")} body={t("Spacerise found no caches, temporary files or leftovers of removed apps.")} />
    {/if}
    {#each everyday as group (group.category)}
      {@render categoryCard(group, false)}
    {/each}
    {#if developer.length > 0}
      <section class="card developer">
        <button class="finding-main dev-head" onclick={() => (devOpen = !showDeveloper)} aria-expanded={showDeveloper} aria-controls="for-developers">
          <span class="chevron" class:down={showDeveloper}><Icon name="chevron" size={14} /></span>
          <span class="dev-text">
            <span class="title">{t("For developers")}</span>
            <span class="desc muted">{t("Project files, package caches and Docker. The Safe ones are already selected.")}</span>
          </span>
          <span class="dev-sums">
            <span class="size">{formatBytes(developerSums.size)}</span>
            <span class="desc" class:muted={developerSums.selected === 0}>
              {tn(developerSums.selected, "{count} selected · {size}", "{count} items selected · {size}", { count: formatCount(developerSums.selected), size: formatBytes(developerSums.selectedSize) })}
            </span>
          </span>
        </button>
        {#if showDeveloper}
          <div id="for-developers">
            {#each developer as group (group.category)}
              {@render categoryCard(group, true)}
            {/each}
          </div>
        {/if}
      </section>
    {/if}
    {#if toVerify.length > 0}
      <section class="card verify">
        <button class="finding-main" onclick={() => (showVerify = !showVerify)} aria-expanded={showVerify} aria-controls="to-verify">
          <span class="title">
            <Icon name="lock" size={15} />
            {t("To verify")}
            <span class="badge neutral">{formatCount(toVerify.length)}</span>
          </span>
          <span class="desc muted">{t("DLL files are never cleaned and are not counted in the totals.")}</span>
        </button>
        {#if showVerify}<div id="to-verify" class="verify-list"><VerifyList entries={toVerify} /></div>{/if}
      </section>
    {/if}
  {/if}

  {#if cleanState.analysis && cleanState.status === "done" && categories.length > 0}
    <div class="bar card">
      <span>{@html th(selection.count === 1 ? "<strong>{count}</strong> item selected · <strong>{size}</strong>" : "<strong>{count}</strong> items selected · <strong>{size}</strong>", { count: formatCount(selection.count), size: formatBytes(selection.size) })}</span>
      {#if onReview}
        <button class="btn primary" disabled={selection.count === 0 || preview.loading} onclick={() => onReview?.(selection.items)}>
          {t("Review & clean…")}
        </button>
      {/if}
    </div>
  {/if}
</section>

{#snippet categoryCard(group: Group, nested: boolean)}
      <section class="group" class:card={!nested}>
        <svelte:element this={nested ? "h3" : "h2"} class="group-title">
          <span>{t(api.CATEGORY_LABELS[group.category])}</span>
          <span class="muted">{formatBytes(group.size)}</span>
        </svelte:element>
        {#each group.findings as finding (finding.rule.id)}
          {@const state = findingState(finding)}
          {@const text = ruleText(finding.rule)}
          <div class="finding">
            <div class="finding-row">
              <input
                type="checkbox"
                checked={state === "all"}
                indeterminate={state === "some"}
                disabled={finding.items.length === 0}
                onchange={() => toggleFinding(finding)}
                aria-label={t("Select all of {name}", { name: text.name })}
              />
              <button class="finding-main" onclick={() => toggleOpen(finding.rule.id)} aria-expanded={open.has(finding.rule.id)}>
                <span class="title">
                  {text.name}
                  <span class="badge {finding.rule.risk}">{t(RISK_LABEL[finding.rule.risk])}</span>
                </span>
                <span class="desc muted">{text.description}</span>
              </button>
              <span class="size">{formatBytes(finding.size)}</span>
            </div>
            {#if finding.error}
              <p class="error"><Icon name="alert" size={14} /> {tb(finding.error)}</p>
            {/if}
            {#if open.has(finding.rule.id)}
              {#if text.note}<p class="note"><Icon name="alert" size={14} /> {text.note}</p>{/if}
              {#if finding.skippedRecent > 0}
                <p class="muted small">{tn(finding.skippedRecent, "{count} recently used item is not offered.", "{count} recently used items are not offered.", { count: finding.skippedRecent })}</p>
              {/if}
              {#if finding.skippedProtected > 0}
                <p class="muted small">{tn(finding.skippedProtected, "{count} protected item is not offered.", "{count} protected items are not offered.", { count: finding.skippedProtected })}</p>
              {/if}
              <ul class="items">
                {#each finding.items as item (item.id)}
                  <li>
                    <label>
                      <input type="checkbox" checked={cleanState.selected.has(item.id)} onchange={() => toggleItem(item)} />
                      <span class="path mono" title={item.action.type === "delete" ? item.label : tb(item.label)}>{itemLabel(item)}</span>
                      {#if item.risk !== finding.rule.risk}<span class="badge {item.risk}">{t(RISK_LABEL[item.risk])}</span>{/if}
                      {#if item.permanent}<span class="badge caution">{t("permanent")}</span>{/if}
                      <span class="item-size">{formatBytes(item.size)}</span>
                    </label>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/each}
      </section>
{/snippet}

<style>
  .page {
    padding: 28px 32px 90px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 980px;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  header p {
    margin: 4px 0 0;
  }

  .running,
  .empty {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px 18px;
  }

  .running p {
    margin: 2px 0 0;
  }

  .empty {
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 36px 24px;
    text-align: center;
  }

  .empty p {
    margin: 0;
    max-width: 520px;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 16px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .btn.big {
    padding: 10px 22px;
    font-size: 15px;
  }

  .legend {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
    text-align: left;
  }

  .hint {
    margin: 6px 0 0;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--review-soft);
    font-size: 13px;
  }

  .spinner {
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    border-radius: 50%;
    border: 3px solid var(--accent-soft);
    border-top-color: var(--accent);
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }

  .summary {
    margin: 0;
  }

  .group {
    padding: 6px 0;
  }

  .developer {
    padding: 8px 0;
  }

  .finding-main.dev-head {
    width: 100%;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    padding: 6px 16px;
    outline-offset: -2px;
  }

  .dev-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .dev-sums {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    white-space: nowrap;
  }

  .chevron {
    display: grid;
    color: var(--text-muted);
  }

  .chevron.down {
    transform: rotate(90deg);
  }

  .group-title {
    margin: 0;
    display: flex;
    justify-content: space-between;
    padding: 10px 16px 6px;
    font-size: 14px;
  }

  .finding {
    border-top: 1px solid var(--border);
    padding: 8px 16px;
  }

  .finding-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .finding-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    border: 0;
    background: none;
    text-align: left;
    padding: 4px 0;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  .desc {
    font-size: 12.5px;
  }

  .size {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .error,
  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 4px 0 4px 28px;
    font-size: 12.5px;
  }

  .error {
    color: var(--review);
  }

  .note {
    color: var(--text-muted);
  }

  .small {
    margin: 4px 0 4px 28px;
    font-size: 12px;
  }

  .items {
    list-style: none;
    margin: 6px 0 4px 28px;
    padding: 0;
    max-height: 280px;
    overflow-y: auto;
  }

  .items label {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 6px;
    border-radius: 6px;
  }

  .items label:hover {
    background: var(--surface-2);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .item-size {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .verify {
    padding: 8px 16px;
  }

  .verify .finding-main {
    width: 100%;
  }

  .verify-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 0;
  }

  .bar {
    position: sticky;
    bottom: 16px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 16px;
  }
</style>
