<script lang="ts">
  import { deletePasskey, listPasskeys } from '#lib/api/client.js';
  import { formatDate } from '#lib/format.js';
  import { addPasskey, passkeysSupported, wasDismissed } from '#lib/passkeys.js';
  import type { Passkey } from '#lib/types.js';

  const supported = passkeysSupported();

  let passkeys = $state<Passkey[]>([]);
  let name = $state('');
  let adding = $state(false);
  let error = $state('');

  async function attempt(action: () => Promise<void>) {
    error = '';
    try {
      await action();
      passkeys = await listPasskeys();
    } catch (err) {
      if (!wasDismissed(err)) error = err instanceof Error ? err.message : 'Something went wrong';
    }
  }

  async function handleAdd(e: Event) {
    e.preventDefault();
    adding = true;
    await attempt(async () => {
      await addPasskey(name.trim());
      name = '';
    });
    adding = false;
  }

  function handleDelete(passkey: Passkey) {
    if (!confirm(`Remove the passkey "${passkey.name}"?`)) return;
    attempt(() => deletePasskey(passkey.id));
  }

  attempt(async () => {});
</script>

<h2>Passkeys</h2>
<div class="card passkeys">
  <p class="text-muted text-sm">
    Sign in with your fingerprint, face or screen lock instead of your password.
  </p>

  {#if error}<p class="error">{error}</p>{/if}

  {#each passkeys as passkey (passkey.id)}
    <div class="passkey">
      <div>
        <strong>{passkey.name}</strong>
        <div class="text-muted text-sm">
          Added {formatDate(passkey.createdAt)}{passkey.lastUsedAt
            ? `, last used ${formatDate(passkey.lastUsedAt)}`
            : ''}
        </div>
      </div>
      <button class="ghost compact" onclick={() => handleDelete(passkey)}>Remove</button>
    </div>
  {/each}

  {#if supported}
    <form onsubmit={handleAdd}>
      <input
        type="text"
        bind:value={name}
        required
        maxlength="64"
        placeholder="Name, e.g. My phone"
        aria-label="Passkey name"
      />
      <button type="submit" class="compact" disabled={adding}>Add passkey</button>
    </form>
  {:else}
    <p class="text-muted text-sm">
      This browser can't create passkeys here. They need HTTPS and a recent browser.
    </p>
  {/if}
</div>

<style>
  .passkeys {
    max-width: 400px;
    margin-bottom: 28px;
    display: grid;
    gap: 14px;
  }

  p {
    margin: 0;
  }

  .passkey {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 14px;
  }

  form {
    display: flex;
    gap: 8px;
  }

  form button {
    flex-shrink: 0;
  }
</style>
