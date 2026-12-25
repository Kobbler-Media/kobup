<script lang="ts">
  import { createInvite, deleteInvite, listInvites } from '#lib/api/client.js';
  import AppPicker from '#lib/components/AppPicker.svelte';
  import CopyField from '#lib/components/CopyField.svelte';
  import { formatDate } from '#lib/format.js';
  import { qrDataUrl } from '#lib/qr.js';
  import type { Invite, Project } from '#lib/types.js';

  let { projects }: { projects: Project[] } = $props();

  let invites = $state<Invite[]>([]);
  let error = $state('');
  let busy = $state(false);
  let created = $state<{ id: string; name: string; url: string } | null>(null);

  let name = $state('');
  let selected = $state<string[]>([]);
  let expiresInDays = $state(7);

  async function attempt(action: () => Promise<void>, failure: string) {
    error = '';
    busy = true;
    try {
      await action();
      invites = await listInvites();
    } catch (err) {
      error = err instanceof Error ? err.message : failure;
    } finally {
      busy = false;
    }
  }

  function handleCreate(e: Event) {
    e.preventDefault();
    attempt(async () => {
      const invite = { name: name.trim(), projectIds: selected, expiresInDays };
      const { id, token } = await createInvite(invite);
      created = { id, name: invite.name, url: `${location.origin}/invite/${token}` };
      name = '';
      selected = [];
    }, 'Failed to create the invite');
  }

  function handleDelete(invite: Invite) {
    if (!invite.usedAt && !confirm(`Withdraw the invite for ${invite.name}?`)) return;
    attempt(async () => {
      await deleteInvite(invite.id);
      if (created?.id === invite.id) created = null;
    }, 'Failed to remove the invite');
  }

  function status(invite: Invite): string {
    if (invite.usedAt) return invite.usedBy ? `Used by ${invite.usedBy}` : 'Used, account deleted';
    const expires = new Date(`${invite.expiresAt.replace(' ', 'T')}Z`);
    return `${expires < new Date() ? 'Expired' : 'Expires'} ${formatDate(invite.expiresAt)}`;
  }

  attempt(async () => {}, 'Failed to load invites');
</script>

<section>
  <h2>Invites</h2>
  <p class="text-muted text-sm intro">
    A link for one person to sign up with. Their account sees only the apps you choose, on every
    device they pair.
  </p>

  {#if error}<p class="error">{error}</p>{/if}

  {#if created}
    <div class="card created">
      {#await qrDataUrl(created.url) then src}
        <img {src} alt="QR code for the invite" />
      {/await}
      <div class="created-body">
        <h3>Invite for {created.name}</h3>
        <p class="text-muted text-sm">Copy it now, it won't be shown again. It works once.</p>
        <CopyField value={created.url} />
        <button class="ghost compact" onclick={() => (created = null)}>Done</button>
      </div>
    </div>
  {:else}
    <form onsubmit={handleCreate} class="card create-form">
      <div class="form-group">
        <label>
          Who is it for?
          <input type="text" bind:value={name} required maxlength="64" placeholder="Sam" />
        </label>
      </div>
      <div class="form-group">
        <span class="field-label">Apps they get</span>
        <AppPicker {projects} bind:selected />
      </div>
      <div class="form-group">
        <label>
          Expires after
          <select bind:value={expiresInDays}>
            <option value={1}>1 day</option>
            <option value={7}>7 days</option>
            <option value={30}>30 days</option>
          </select>
        </label>
      </div>
      <button type="submit" disabled={busy || selected.length === 0}>Create invite</button>
    </form>
  {/if}

  {#if invites.length > 0}
    <div class="table-scroll">
      <table>
        <thead>
          <tr><th>For</th><th>Apps</th><th>Status</th><th>Actions</th></tr>
        </thead>
        <tbody>
          {#each invites as invite (invite.id)}
            <tr>
              <td><strong>{invite.name}</strong></td>
              <td>{invite.apps || 'None left'}</td>
              <td class="text-muted">{status(invite)}</td>
              <td>
                <button class="danger compact" disabled={busy} onclick={() => handleDelete(invite)}>
                  {invite.usedAt ? 'Remove' : 'Withdraw'}
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  section {
    margin-top: 32px;
  }

  .intro {
    margin-bottom: 12px;
  }

  .create-form {
    max-width: 400px;
    margin-bottom: 20px;
  }

  .created {
    display: flex;
    flex-wrap: wrap;
    gap: 20px;
    margin-bottom: 20px;
  }

  .created img {
    width: 140px;
    height: 140px;
    border-radius: 12px;
  }

  .created-body {
    flex: 1;
    min-width: 240px;
    display: grid;
    gap: 8px;
    justify-items: start;
  }
</style>
