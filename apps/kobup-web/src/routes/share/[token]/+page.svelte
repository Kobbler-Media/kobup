<script lang="ts">
  import { page } from '$app/state';
  import { getSharedProject, ApiError } from '#lib/api/client.js';
  import { abiLabel, androidVersion } from '#lib/android.js';
  import AppIcon from '#lib/components/AppIcon.svelte';
  import DownloadCard from '#lib/components/DownloadCard.svelte';
  import FollowInKobup from '#lib/components/FollowInKobup.svelte';
  import type { SharedProject } from '#lib/types.js';

  let project = $state<SharedProject | null>(null);
  let status = $state<string | undefined>('Loading…');

  let downloads = $derived(
    project?.release?.downloads.map((d) => ({
      url: d.url,
      sizeBytes: d.sizeBytes,
      label: d.isUniversal ? undefined : abiLabel(d.supportedAbis)
    }))
  );
  let minSdk = $derived(project?.release?.downloads[0]?.minSdk);

  async function load() {
    try {
      project = await getSharedProject(page.params.token as string);
      status = project.release ? undefined : 'Nothing has been released yet. Check back soon.';
    } catch (err) {
      status =
        err instanceof ApiError && err.status === 404
          ? 'This link has expired or been removed. Ask whoever sent it for a new one.'
          : 'Could not load this app. Try again in a moment.';
    }
  }
  load();
</script>

<svelte:head>
  <title>{project ? `Get ${project.name}` : 'Kobup'}</title>
  <!-- The URL is the credential, so it must not leak to other sites or search engines. -->
  <meta name="referrer" content="no-referrer" />
  <meta name="robots" content="noindex" />
</svelte:head>

{#snippet icon()}
  {#if project}
    <AppIcon iconUrl={project.iconUrl} name={project.name} size={88} />
  {:else}
    <img src="/favicon.svg" alt="" width="88" height="88" />
  {/if}
{/snippet}

<DownloadCard
  {icon}
  {status}
  title={project?.name ?? 'Kobup'}
  tagline={project?.description}
  versionName={project?.release?.versionName}
  publishedAt={project?.release?.publishedAt}
  requires={minSdk ? androidVersion(minSdk) : undefined}
  notes={project?.release?.releaseNotes}
  {downloads}
  qrUrl={page.url.href}
>
  {#if project?.updates}
    <FollowInKobup
      name={project.name}
      token={page.params.token as string}
      serverUrl={project.serverUrl}
    />
  {/if}
</DownloadCard>
