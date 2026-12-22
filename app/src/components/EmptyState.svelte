<script lang="ts">
  // What a page shows when it has nothing to list yet, or found nothing.
  import Icon from "./Icon.svelte";

  let { icon, heading, body }: { icon: string; heading: string; body: string } = $props();
</script>

<div class="card empty">
  <span class="empty-icon"><Icon name={icon} size={28} /></span>
  <h2>{heading}</h2>
  <p class="muted">{body}</p>
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 36px 24px;
    text-align: center;
  }

  h2 {
    font-size: 18px;
  }

  p {
    margin: 0;
    max-width: 480px;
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
</style>
