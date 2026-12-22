<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  // Marks a DLL or similar file: Spacerise shows it but never cleans it.
  import Icon from "./Icon.svelte";

  /** Only the lock, where the name of the file needs the room. */
  let { compact = false }: { compact?: boolean } = $props();
</script>

{#if compact}
  <span class="badge neutral icon" role="img" aria-label={t("To verify")} title={t("To verify") + ": " + t("Programs may need this file. Spacerise never removes it.")}><Icon name="lock" size={11} /></span>
{:else}
<span class="badge neutral" title={t("Programs may need this file. Spacerise never removes it.")}>
  <Icon name="lock" size={11} />
  {t("To verify")}
</span>
{/if}

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .icon {
    padding: 3px 5px;
  }
</style>
