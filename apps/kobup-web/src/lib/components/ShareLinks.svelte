<script lang="ts">
  import { createShareLink, deleteShareLink, listShareLinks } from '#lib/api/client.js';
  import CopyField from '#lib/components/CopyField.svelte';
  import { formatDate } from '#lib/format.js';
  import { qrDataUrl } from '#lib/qr.js';
  import type { ProjectDetail, ShareLink } from '#lib/types.js';

  let { project }: { project: ProjectDetail } = $props();

  let links = $state<ShareLink[]>([]);
  let error = $state('');
  let creating = $state(false);
  let created = $state<{ id: string; name: string; url: string } | null>(null);

  let name = $state('');
  let channelId = $derived((project.channels.find((c) => c.isDefault) ?? project.channels[0])?.id);
  let expiresInDays = $state<number | null>(30);

  const EXPIRIES = [
    { label: '1 day', days: 1 },
    { label: '7 days', days: 7 },
    { label: '30 days', days: 30 },
    { label: '1 year', days: 365 },
    { label: 'Never', days: null }
  ];

  async function attempt(action: () => Promise<void>, failure: string) {
    error = '';
    try {
      await action();
      links = await listShareLinks(project.id);
    } catch (err) {
      error = err instanceof Error ? err.message : failure;
    }
  }

  async function handleCreate(e: Event) {
    e.preventDefault();
    if (!channelId) return;
    const link = { name: name.trim(), channelId, expiresInDays };
    creating = true;
    await attempt(async () => {
      const { id, token } = await createShareLink(project.id, link);
      created = { id, name: link.name, url: `${location.origin}/share/${token}` };
      name = '';
    }, 'Failed to create the link');
    creating = false;
  }

  async function handleDelete(link: ShareLink) {
    if (!confirm(`Remove the link "${link.name}"? It stops working straight away.`)) return;
    await attempt(async () => {
      await deleteShareLink(link.id);
      if (created?.id === link.id) created = null;
    }, 'Failed to remove the link');
  }

  function isExpired(link: ShareLink): boolean {
    return !!link.expiresAt && new Date(`${link.expiresAt.replace(' ', 'T')}Z`) < new Date();
  }

  attempt(async () => {}, 'Failed to load share links');
</script>

<section>
  <h2>Share links</h2>
  <p class="text-muted text-sm intro">
    Anyone with a link can see this app and download its latest release, no account needed.
  </p>

  {#if error}<p class="error">{error}</p>{/if}

  {#if created}
    <div class="card created">
      {#await qrDataUrl(created.url) then src}
        <img {src} alt="QR code for the share link" />
      {/await}
      <div class="created-body">
        <h3>Link for {created.name}</h3>
        <p class="text-muted text-sm">Copy it now, it won't be shown again.</p>
        <CopyField value={created.url} />
        <div class="actions">
          <a href={created.url} target="_blank" rel="noreferrer" class="btn alt compact">Open</a>
          <button class="ghost compact" onclick={() => (created = null)}>Done</button>
        </div>
      </div>
    </div>
  {/if}

  <form onsubmit={handleCreate} class="create">
    <label>
      Who is it for?
      <input type="text" bind:value={name} required maxlength="64" placeholder="Beta testers" />
    </label>
    {#if project.channels.length > 1}
      <label>
        Channel
        <select bind:value={channelId}>
          {#each project.channels as channel (channel.id)}
            <option value={channel.id}>{channel.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    <label>
      Expires after
      <select bind:value={expiresInDays}>
        {#each EXPIRIES as { label, days } (label)}
          <option value={days}>{label}</option>
        {/each}
      </select>
    </label>
    <button type="submit" class="compact" disabled={creating || !channelId}>Create link</button>
  </form>

  {#if links.length > 0}
    <div class="table-scroll">
      <table>
        <thead>
          <tr><th>For</th><th>Channel</th><th>Expires</th><th>Last opened</th><th></th></tr>
        </thead>
        <tbody>
          {#each links as link (link.id)}
            <tr>
              <td><strong>{link.name}</strong></td>
              <td>{link.channel}</td>
              <td>
                {#if isExpired(link)}
                  <span class="badge danger">Expired</span>
                {:else}
                  {link.expiresAt ? formatDate(link.expiresAt) : 'Never'}
                {/if}
              </td>
              <td class="text-muted">
                {link.lastUsedAt ? formatDate(link.lastUsedAt) : 'Not yet'}
              </td>
              <td>
                <button class="danger compact" onclick={() => handleDelete(link)}>Remove</button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .intro {
    margin: 0 0 12px;
  }

  .create {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: end;
    margin-bottom: 16px;
  }

  .create label {
    flex: 1 1 140px;
    max-width: 240px;
  }

  .created {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
    align-items: center;
    border-color: var(--accent);
    margin-bottom: 16px;
    max-width: 640px;
  }

  .created img {
    width: 120px;
    height: 120px;
    border-radius: 10px;
  }

  .created-body {
    flex: 1 1 260px;
    display: grid;
    gap: 10px;
  }

  .created-body h3,
  .created-body p {
    margin: 0;
  }
</style>
