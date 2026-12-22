<script lang="ts">
  // Opens and closes the details of a DLL file, shown in place by the list it is in.
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let { path, open, controls, onToggle }: { path: string; open: boolean; controls: string; onToggle: () => void } = $props();
</script>

<button
  class="btn small ghost"
  aria-expanded={open}
  aria-controls={open ? controls : undefined}
  aria-label="{t('Who uses it?')} {path}"
  onclick={onToggle}
>
  <Icon name="question" size={14} />
  {t("Who uses it?")}
</button>
