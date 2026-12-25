<script lang="ts">
  import { setUserProjects } from '#lib/api/client.js';
  import AppPicker from '#lib/components/AppPicker.svelte';
  import type { Project, User } from '#lib/types.js';

  interface Props {
    user: User;
    projects: Project[];
    onsaved: () => void;
  }

  let { user, projects, onsaved }: Props = $props();

  let editing = $state(false);
  let everything = $state(true);
  let selected = $state<string[]>([]);
  let saving = $state(false);
  let error = $state('');

  let summary = $derived(
    user.projectIds === null
      ? 'All apps'
      : projects
          .filter((p) => user.projectIds?.includes(p.id))
          .map((p) => p.name)
          .join(', ') || 'No apps'
  );

  function edit() {
    everything = user.projectIds === null;
    selected = [...(user.projectIds ?? [])];
    error = '';
    editing = true;
  }

  async function save() {
    saving = true;
    error = '';
    try {
      await setUserProjects(user.id, everything ? null : selected);
      editing = false;
      onsaved();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save';
    } finally {
      saving = false;
    }
  }
</script>

{#if user.role === 'admin'}
  All apps
{:else if !editing}
  {summary}
  <button class="ghost compact" onclick={edit}>Change</button>
{:else}
  {#if error}<p class="error">{error}</p>{/if}
  <label class="everything">
    <input type="checkbox" bind:checked={everything} />
    All apps
  </label>
  {#if !everything}<AppPicker {projects} bind:selected />{/if}
  <div class="actions">
    <button class="compact" onclick={save} disabled={saving}>Save</button>
    <button class="alt compact" onclick={() => (editing = false)}>Cancel</button>
  </div>
{/if}

<style>
  .everything {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }

  .actions {
    margin-top: 10px;
  }
</style>
