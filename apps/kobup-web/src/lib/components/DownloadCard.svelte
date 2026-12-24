<script lang="ts">
  import type { Snippet } from 'svelte';
  import { formatDate, formatSize } from '#lib/format.js';
  import { qrDataUrl } from '#lib/qr.js';

  interface Download {
    url: string;
    sizeBytes: number;
    label?: string;
  }

  interface Props {
    icon: Snippet;
    title: string;
    tagline?: string;
    versionName?: string;
    publishedAt?: string | null;
    requires?: string;
    notes?: string | null;
    downloads?: Download[];
    qrUrl?: string;
    status?: string;
    children?: Snippet;
  }

  let {
    icon,
    title,
    tagline,
    versionName,
    publishedAt,
    requires,
    notes,
    downloads = [],
    qrUrl,
    status,
    children
  }: Props = $props();

  let primary = $derived(downloads[0]);
  let others = $derived(downloads.slice(1));
  let meta = $derived(
    [
      primary && formatSize(primary.sizeBytes),
      requires,
      publishedAt && `Released ${formatDate(publishedAt)}`
    ].filter(Boolean)
  );
</script>

{#snippet downloadIcon()}
  <svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor">
    <path d="M5 20h14v-2H5v2zM19 9h-4V3H9v6H5l7 7 7-7z"></path>
  </svg>
{/snippet}

<div class="page">
  <main class="card">
    <div class="icon">{@render icon()}</div>
    <h1>{title}</h1>
    {#if tagline}<p class="tagline">{tagline}</p>{/if}

    {#if status}
      <p class="status">{status}</p>
    {:else if primary}
      <p class="version">Version {versionName}</p>
      <p class="meta">{meta.join(' · ')}</p>

      <a class="download-btn" href={primary.url} download>
        {@render downloadIcon()}
        Download{primary.label ? ` for ${primary.label}` : ' APK'}
      </a>

      {#if others.length > 0}
        <details>
          <summary>Smaller downloads by device type</summary>
          {#each others as other (other.url)}
            <a class="other" href={other.url} download>
              <span>{other.label ?? 'APK'}</span>
              <span class="meta">{formatSize(other.sizeBytes)}</span>
            </a>
          {/each}
        </details>
      {/if}

      {@render children?.()}

      {#if notes}
        <section class="notes">
          <h2>What's new</h2>
          <p>{notes}</p>
        </section>
      {/if}

      {#if qrUrl}
        {#await qrDataUrl(qrUrl) then src}
          <div class="qr">
            <img {src} alt="QR code for this download" />
            <p class="meta">Scan to open on your phone</p>
          </div>
        {/await}
      {/if}

      <p class="hint">
        After downloading, open the APK to install. You may need to allow installing apps from your
        browser in Android settings.
      </p>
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

  .card {
    border-radius: 24px;
    padding: 36px 32px;
    width: 100%;
    max-width: 400px;
    box-shadow: var(--shadow);
    text-align: center;
  }

  .icon {
    display: flex;
    justify-content: center;
    margin-bottom: 16px;
  }

  h1 {
    margin: 0;
    font-size: 24px;
  }

  p {
    margin: 0;
  }

  .tagline {
    color: var(--muted);
    margin-top: 6px;
  }

  .status {
    color: var(--muted);
    margin-top: 24px;
  }

  .version {
    margin-top: 20px;
    font-weight: 600;
  }

  .meta {
    font-size: 12px;
    color: var(--muted);
  }

  .download-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin-top: 16px;
    padding: 14px 20px;
    border-radius: 14px;
    background: var(--accent);
    color: #1d130c;
    font-weight: 700;
    font-size: 15px;
    transition: filter 0.15s;
  }

  .download-btn:hover {
    filter: brightness(1.1);
    text-decoration: none;
  }

  details {
    margin-top: 14px;
    font-size: 13px;
    text-align: left;
  }

  summary {
    color: var(--muted);
    cursor: pointer;
    text-align: center;
  }

  .other {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 12px;
    margin-top: 8px;
    border: 1px solid var(--ring);
    border-radius: 12px;
    color: var(--ink);
  }

  .other:hover {
    border-color: var(--accent);
    text-decoration: none;
  }

  .notes {
    margin: 24px 0 0;
    text-align: left;
  }

  .notes h2 {
    font-size: 13px;
    margin: 0 0 6px;
  }

  .notes p {
    font-size: 13px;
    color: var(--muted);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .qr {
    margin-top: 24px;
  }

  .qr img {
    width: 160px;
    height: 160px;
    border-radius: 12px;
  }

  /* Already on the phone the code is for. */
  @media (max-width: 600px) {
    .qr {
      display: none;
    }
  }

  .hint {
    margin-top: 20px;
    font-size: 12px;
    color: var(--muted);
  }
</style>
