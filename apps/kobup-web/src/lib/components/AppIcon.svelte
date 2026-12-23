<script lang="ts">
  import { assetUrl } from '#lib/api/client.js';

  let {
    iconUrl,
    name,
    size = 40
  }: { iconUrl: string | null; name: string; size?: number } = $props();
  let failedUrl = $state<string | null>(null);
</script>

{#if iconUrl && iconUrl !== failedUrl}
  <img
    src={assetUrl(iconUrl)}
    alt=""
    class="app-icon"
    style:--size="{size}px"
    onerror={() => (failedUrl = iconUrl)}
  />
{:else}
  <div class="app-icon placeholder" style:--size="{size}px">{name.charAt(0).toUpperCase()}</div>
{/if}

<style>
  .app-icon {
    width: var(--size);
    height: var(--size);
    border-radius: calc(var(--size) * 0.24);
    object-fit: cover;
    flex-shrink: 0;
  }

  .placeholder {
    background: var(--accent-dim);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 700;
    font-size: calc(var(--size) * 0.42);
  }
</style>
