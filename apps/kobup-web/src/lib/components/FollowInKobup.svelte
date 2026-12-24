<script lang="ts">
  import { isAndroid, openInKobupUrl } from '#lib/android.js';

  let { name, token, serverUrl }: { name: string; token: string; serverUrl: string } = $props();
</script>

<section>
  <h2>Get updates automatically</h2>
  {#if isAndroid()}
    <p>Kobup installs {name} and keeps it up to date. This link signs you in, no account needed.</p>
    <ol>
      <li><a href="/get" target="_blank">Install Kobup</a> if you don't have it</li>
      <li>Come back here and open this link in it</li>
    </ol>
    <a class="btn alt" href={openInKobupUrl(token, serverUrl)}>Open in Kobup</a>
  {:else}
    <p>Open this link on your Android phone to follow {name} in the Kobup app.</p>
  {/if}
</section>

<style>
  section {
    margin-top: 24px;
    padding: 16px;
    border: 1px solid var(--ring);
    border-radius: 14px;
    text-align: left;
    font-size: 13px;
    color: var(--muted);
  }

  h2 {
    font-size: 14px;
    margin: 0 0 6px;
    color: var(--ink);
  }

  p,
  ol {
    margin: 0;
  }

  ol {
    padding-left: 18px;
    margin: 10px 0 14px;
    display: grid;
    gap: 4px;
  }

  .btn {
    display: block;
    text-align: center;
  }
</style>
