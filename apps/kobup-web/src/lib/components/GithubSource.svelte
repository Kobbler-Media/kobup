<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    fetchGithubVersion,
    getGithubStatus,
    linkGithub,
    syncGithub,
    unlinkGithub
  } from '#lib/api/client.js';
  import ReleaseNotes from '#lib/components/ReleaseNotes.svelte';
  import { formatDate } from '#lib/format.js';
  import { parseRepo } from '#lib/github.js';
  import { isAdmin } from '#lib/session.svelte.js';
  import type { GithubStatus } from '#lib/types.js';

  const POLL_MS = 2000;

  /** `onchange` runs when the project may have new releases. */
  let { projectId, onchange }: { projectId: string; onchange: () => void } = $props();

  let status = $state<GithubStatus | null>(null);
  let error = $state('');
  let busy = $state(false);
  let fetching = $state<string | null>(null);
  let repository = $state('');
  let assetPattern = $state('');
  let gone = false;

  let slug = $derived(status?.source && `${status.source.owner}/${status.source.repo}`);
  let older = $derived(status?.versions.filter((v) => !v.stored) ?? []);

  onDestroy(() => (gone = true));

  const wait = () => new Promise((resolve) => setTimeout(resolve, POLL_MS));

  async function attempt(action: () => Promise<void>, failure: string) {
    error = '';
    busy = true;
    try {
      await action();
    } catch (err) {
      error = err instanceof Error ? err.message : failure;
    } finally {
      busy = false;
    }
  }

  async function follow() {
    status = await getGithubStatus(projectId);
    if (!status.checking) return;
    while (status.checking && !gone) {
      await wait();
      status = await getGithubStatus(projectId);
    }
    onchange();
  }

  function handleLink(e: Event) {
    e.preventDefault();
    const repo = parseRepo(repository);
    if (!repo) {
      error = 'Enter the repository as owner/name or its GitHub URL';
      return;
    }
    attempt(async () => {
      await linkGithub(projectId, { ...repo, releaseAssetPattern: assetPattern.trim() || null });
      await follow();
    }, 'Failed to link the repository');
  }

  function handleSync() {
    attempt(async () => {
      await syncGithub(projectId);
      await follow();
    }, 'Failed to check GitHub');
  }

  function handleUnlink() {
    if (!confirm('Unlink the repository? Versions already on this server stay.')) return;
    attempt(async () => {
      await unlinkGithub(projectId);
      await follow();
    }, 'Failed to unlink the repository');
  }

  function handleFetch(id: string) {
    fetching = id;
    attempt(async () => {
      while (!gone && (await fetchGithubVersion(projectId, id)).status === 'fetching') await wait();
      await follow();
      onchange();
    }, 'Failed to fetch the version').finally(() => (fetching = null));
  }

  attempt(follow, 'Failed to load the GitHub history');
</script>

<section>
  <h2>GitHub</h2>
  {#if error}<p class="error">{error}</p>{/if}

  {#if status?.source}
    <div class="linked">
      <a href="https://github.com/{slug}/releases" target="_blank" rel="noreferrer">
        {slug}
      </a>
      {#if status.checking}<span class="text-muted text-sm">Checking…</span>{/if}
      {#if isAdmin()}
        <button class="alt compact" onclick={handleSync} disabled={busy}>Check now</button>
        <button class="ghost compact" onclick={handleUnlink} disabled={busy}>Unlink</button>
      {/if}
    </div>
    {#if status.error}<p class="error">Last check failed: {status.error}</p>{/if}

    {#if older.length > 0}
      <p class="text-muted text-sm">
        {older.length} more {older.length === 1 ? 'version' : 'versions'} on GitHub. Kobup can install
        any of them; this server fetches the APKs when one is first asked for.
      </p>
      <div class="history">
        {#each older as version (version.id)}
          <details>
            <summary>
              <strong>{version.versionName}</strong>
              {#if version.prerelease}<span class="badge draft">Pre-release</span>{/if}
              <span class="text-muted text-sm">
                {version.publishedAt ? formatDate(version.publishedAt) : ''}
              </span>
              {#if isAdmin()}
                <button
                  class="alt compact"
                  disabled={busy}
                  onclick={(e) => {
                    e.preventDefault();
                    handleFetch(version.id);
                  }}
                >
                  {fetching === version.id ? 'Fetching…' : 'Fetch now'}
                </button>
              {/if}
            </summary>
            <ReleaseNotes notes={version.releaseNotes ?? 'No release notes.'} />
          </details>
        {/each}
      </div>
    {:else if status.versions.length === 0 && !status.checking}
      <p class="text-muted text-sm">No release in this repository has a matching APK.</p>
    {/if}
  {:else if status && isAdmin()}
    <p class="text-muted text-sm">
      Link a repository to publish its releases here. Devices can then read every changelog and go
      back to any version.
    </p>
    <form onsubmit={handleLink} class="card link-form">
      <div class="form-group">
        <label>
          Repository
          <input type="text" bind:value={repository} required placeholder="owner/name" />
        </label>
      </div>
      <div class="form-group">
        <label>
          APK file name pattern
          <input type="text" bind:value={assetPattern} placeholder="Any .apk file" />
        </label>
        <p class="text-muted text-sm hint">
          A regular expression, for repositories that release more than one app.
        </p>
      </div>
      <button type="submit" disabled={busy}>{busy ? 'Linking…' : 'Link'}</button>
    </form>
  {:else if status}
    <p class="text-muted text-sm">No repository is linked.</p>
  {/if}
</section>

<style>
  .linked {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 12px;
  }

  .link-form {
    max-width: 480px;
  }

  .hint {
    margin-top: 4px;
  }

  .history {
    max-height: 480px;
    overflow-y: auto;
    border: 1px solid var(--ring);
    border-radius: 12px;
  }

  details {
    padding: 10px 14px;
  }

  details + details {
    border-top: 1px solid var(--ring);
  }

  summary {
    display: flex;
    align-items: center;
    gap: 10px;
    cursor: pointer;
  }

  summary button {
    margin-left: auto;
  }
</style>
