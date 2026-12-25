<script lang="ts">
  import DOMPurify from 'dompurify';
  import { marked } from 'marked';

  let { notes }: { notes: string } = $props();

  // Anyone who can publish to a linked repository writes these, so they are not trusted.
  let html = $derived(
    DOMPurify.sanitize(marked.parse(notes, { async: false, breaks: true }), {
      FORBID_TAGS: ['style', 'form', 'input', 'button'],
      FORBID_ATTR: ['style', 'class', 'id']
    })
  );
</script>

<div class="notes">
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitized above -->
  {@html html}
</div>

<style>
  .notes {
    font-size: 13px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .notes :global(:first-child) {
    margin-top: 0;
  }

  .notes :global(:last-child) {
    margin-bottom: 0;
  }

  .notes :global(:is(h1, h2, h3, h4)) {
    font-size: 14px;
    color: var(--ink);
    margin: 12px 0 4px;
  }

  .notes :global(:is(ul, ol)) {
    margin: 4px 0;
    padding-left: 20px;
  }

  .notes :global(img) {
    max-width: 100%;
  }
</style>
