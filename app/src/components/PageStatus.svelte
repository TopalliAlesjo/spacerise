<script lang="ts">
  // Tells screen readers when long work on a page starts and when it ends, and nothing in
  // between. Always on the page: a status that appears together with its text is often not read.
  let { running, start, end = "" }: { running: boolean; start: string; end?: string } = $props();

  // What an earlier visit found is not news.
  let worked = $state(false);
  $effect(() => {
    if (running) worked = true;
  });
</script>

<p class="sr-only" role="status">{running ? start : worked ? end : ""}</p>

<style>
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
</style>
