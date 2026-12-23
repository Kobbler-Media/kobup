<script lang="ts">
  let { value }: { value: string } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(value);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<div class="copy-field">
  <input type="text" readonly {value} onfocus={(e) => e.currentTarget.select()} />
  <!-- Browsers only expose the clipboard over HTTPS and on localhost. -->
  {#if navigator.clipboard}
    <button type="button" class="compact" onclick={copy}>{copied ? 'Copied' : 'Copy'}</button>
  {/if}
</div>

<style>
  .copy-field {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .copy-field input {
    font-family: 'SF Mono', 'Cascadia Code', monospace;
    font-size: 12px;
  }
</style>
