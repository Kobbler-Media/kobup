<script lang="ts">
  import { page } from '$app/state';
  import { acceptInvite, ApiError, getInvite } from '#lib/api/client.js';
  import AppIcon from '#lib/components/AppIcon.svelte';
  import type { InvitedApp } from '#lib/types.js';

  const token = page.params.token as string;

  let apps = $state<InvitedApp[]>([]);
  let status = $state('Loading…');
  let error = $state('');
  let email = $state('');
  let password = $state('');
  let submitting = $state(false);
  let joined = $state(false);

  async function load() {
    try {
      apps = (await getInvite(token)).apps;
      status = '';
    } catch (err) {
      status =
        err instanceof ApiError && err.status === 404
          ? 'This invite has been used, has expired or was withdrawn. Ask whoever sent it for a new one.'
          : 'Could not load this invite. Try again in a moment.';
    }
  }
  load();

  async function handleSubmit(e: Event) {
    e.preventDefault();
    error = '';
    submitting = true;
    try {
      await acceptInvite(token, email, password);
      joined = true;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Could not sign you up';
    } finally {
      submitting = false;
    }
  }
</script>

<svelte:head>
  <title>Join Kobup</title>
  <!-- The URL is the credential, so it must not leak to other sites or search engines. -->
  <meta name="referrer" content="no-referrer" />
  <meta name="robots" content="noindex" />
</svelte:head>

<div class="page">
  <main class="card">
    <img src="/favicon.svg" alt="" width="72" height="72" />
    {#if status}
      <h1>Kobup</h1>
      <p class="text-muted">{status}</p>
    {:else if joined}
      <h1>You're in</h1>
      <p class="text-muted">Now set up Kobup on each phone or TV you want the apps on:</p>
      <ol>
        <li><a href="/get" target="_blank">Install Kobup</a> on the device</li>
        <li>Open it. It shows a PIN</li>
        <!-- A full load, so the page picks up the new sign-in. -->
        <li><a href="/pin-login" data-sveltekit-reload>Enter the PIN here</a></li>
      </ol>
    {:else}
      <h1>You're invited to Kobup</h1>
      <p class="text-muted">
        It installs these apps on your Android devices and keeps them updated.
      </p>
      <ul>
        {#each apps as app (app.name)}
          <li>
            <AppIcon iconUrl={app.iconUrl} name={app.name} size={40} />
            <div>
              <strong>{app.name}</strong>
              {#if app.description}<p class="text-muted text-sm">{app.description}</p>{/if}
            </div>
          </li>
        {/each}
      </ul>
      {#if error}<p class="error">{error}</p>{/if}
      <form onsubmit={handleSubmit}>
        <label>
          Email
          <input type="email" autocomplete="username" bind:value={email} required />
        </label>
        <label>
          Choose a password
          <input
            type="password"
            autocomplete="new-password"
            bind:value={password}
            required
            minlength={8}
            placeholder="At least 8 characters"
          />
        </label>
        <button type="submit" disabled={submitting}>
          {submitting ? 'Signing up…' : 'Create account'}
        </button>
      </form>
    {/if}
  </main>
</div>

<style>
  .page {
    min-height: 100dvh;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }

  main {
    width: 100%;
    max-width: 400px;
    display: grid;
    gap: 14px;
    padding: 32px;
    border-radius: 24px;
    box-shadow: var(--shadow);
  }

  main > img {
    justify-self: center;
  }

  h1 {
    margin: 0;
    font-size: 24px;
    text-align: center;
  }

  p {
    margin: 0;
  }

  main > p {
    text-align: center;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }

  ul li {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  ol {
    margin: 0;
    padding-left: 20px;
    display: grid;
    gap: 8px;
  }

  form {
    display: grid;
    gap: 12px;
  }

  form button {
    justify-content: center;
  }
</style>
