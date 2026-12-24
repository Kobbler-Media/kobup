<script lang="ts">
  import { onMount } from 'svelte';
  import { listDevices, removeDevice } from '#lib/api/client.js';
  import type { Device } from '#lib/types.js';

  let devices = $state<Device[]>([]);
  let loading = $state(true);
  let error = $state('');

  function removalPrompt(device: Device): string {
    const base = `Remove "${device.deviceName}"?`;
    if (device.guest) {
      return `${base} It is signed out, but can join again with a share link that still works.`;
    }
    if (device.userEmail) return `${base} It is signed out and has to be paired again.`;
    return `${base} It hasn't checked in recently enough to be signed out, so this only takes it off the list.`;
  }

  async function handleRemove(device: Device) {
    if (!confirm(removalPrompt(device))) return;
    error = '';
    try {
      await removeDevice(device.id);
      devices = devices.filter((d) => d.id !== device.id);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to remove the device';
    }
  }

  onMount(async () => {
    try {
      devices = await listDevices();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to load devices';
    } finally {
      loading = false;
    }
  });
</script>

<div class="page-header">
  <h1>Devices</h1>
  {#if !loading && devices.length > 0}
    <span class="badge">{devices.length} registered</span>
  {/if}
</div>

{#if loading}
  <p class="loading">Loading devices...</p>
{:else if devices.length === 0 && !error}
  <div class="empty-state">
    <p>No devices registered yet.</p>
  </div>
{:else}
  {#if error}<p class="error">{error}</p>{/if}
  <div class="table-scroll">
    <table>
      <thead>
        <tr>
          <th>Name</th>
          <th>Signed in as</th>
          <th>Platform</th>
          <th>SDK</th>
          <th>TV</th>
          <th>Kobup Version</th>
          <th>Last Seen</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each devices as device (device.id)}
          <tr>
            <td><strong>{device.deviceName}</strong></td>
            <td>
              {#if device.guest}
                <span class="badge">Guest</span> {device.sharedAs ?? 'no links left'}
              {:else}
                {device.userEmail ?? '-'}
              {/if}
            </td>
            <td>{device.platform}</td>
            <td>{device.sdkInt ?? '-'}</td>
            <td>
              {#if device.isTv}
                <span class="badge warning">TV</span>
              {:else}
                <span class="text-muted">-</span>
              {/if}
            </td>
            <td>{device.kobupVersion ?? '-'}</td>
            <td class="text-muted">{new Date(device.lastSeenAt).toLocaleString()}</td>
            <td>
              <button class="danger compact" onclick={() => handleRemove(device)}>Remove</button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

<style>
  .empty-state {
    text-align: center;
    padding: 48px 20px;
    color: var(--muted);
  }
</style>
