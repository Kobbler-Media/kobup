<script lang="ts">
  let { value = $bindable() }: { value: string } = $props();
</script>

<div class="form-group">
  <label>
    APK file name pattern
    <input type="text" bind:value placeholder="Any Android .apk file" />
  </label>
  <p class="text-muted text-sm hint">
    A regular expression, for repositories that release more than one app.
  </p>
</div>

<style>
  .hint {
    margin-top: 4px;
  }
</style>
