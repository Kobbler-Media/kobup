<script lang="ts">
  import AppIcon from '#lib/components/AppIcon.svelte';
  import type { Project } from '#lib/types.js';

  let { projects, selected = $bindable() }: { projects: Project[]; selected: string[] } = $props();

  // Everyone gets Kobup itself, so that it can update.
  let choices = $derived(projects.filter((p) => p.slug !== 'kobup'));
</script>

<div class="apps">
  {#each choices as project (project.id)}
    <label>
      <input type="checkbox" value={project.id} bind:group={selected} />
      <AppIcon iconUrl={project.iconUrl} name={project.name} size={28} />
      {project.name}
    </label>
  {:else}
    <p class="text-muted text-sm">There are no apps to choose from yet.</p>
  {/each}
</div>

<style>
  .apps {
    display: grid;
    gap: 6px;
    max-height: 260px;
    overflow-y: auto;
  }

  label {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
</style>
