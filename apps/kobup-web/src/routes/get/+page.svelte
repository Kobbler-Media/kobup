<script lang="ts">
  import { page } from '$app/state';
  import { getLatestRelease, ApiError } from '#lib/api/client.js';
  import DownloadCard from '#lib/components/DownloadCard.svelte';
  import type { LatestRelease } from '#lib/types.js';

  let release = $state<LatestRelease | null>(null);
  let status = $state<string | undefined>('Loading latest release…');

  async function load() {
    try {
      release = await getLatestRelease('kobup');
      status = undefined;
    } catch (err) {
      status =
        err instanceof ApiError && err.status === 404
          ? 'No Kobup release has been published yet.'
          : 'Could not load the latest release.';
    }
  }
  load();
</script>

<svelte:head>
  <title>Get Kobup</title>
</svelte:head>

{#snippet icon()}
  <img src="/favicon.svg" alt="" width="88" height="88" />
{/snippet}

<DownloadCard
  {icon}
  {status}
  title="Kobup"
  tagline="Keeps your sideloaded Android apps up to date"
  versionName={release?.versionName}
  downloads={release ? [{ url: release.downloadUrl, sizeBytes: release.sizeBytes }] : []}
  qrUrl={page.url.href}
>
  <p class="tv">
    On a TV, open <strong>{page.url.host}/tv</strong> in the Downloader app. With Kobup on your phone,
    Settings → Set up a TV does it for you.
  </p>
</DownloadCard>

<style>
  .tv {
    margin: 20px 0 0;
    font-size: 13px;
    color: var(--muted);
  }
</style>
