<script lang="ts">
  import { choiceColor, pillColor } from './colors';
  import type { CellLook } from './format';
  import { scheme } from './scheme.svelte';
  import { store } from './store.svelte';

  /**
   * A UDA's value that is one of its choices (spec 0034): a pill in the value's own colour, the same wherever it is
   * shown; grey for a value not among the choices. `label`: what it says, when a transformation changed the value's words
   * (the colour still follows the value). A table's pill is drawn from the engine's `look` (spec 0042); the task's
   * details and a Kanban card still give the UDA's `name` and the value's `choice` until they move to the engine too.
   */
  let {
    name = '',
    value,
    choice = -1,
    label,
    look,
  }: { name?: string; value: string; choice?: number; label?: string; look?: CellLook } = $props();
  const hue = $derived(
    look
      ? pillColor(look, scheme.dark)
      : choiceColor(name.split('.')[0], value, choice, store.config?.colors, scheme.dark),
  );
</script>

<span class="choice" class:other={hue == null} style={hue ? `--hue:${hue}` : undefined}>{label ?? value}</span>

<style>
  .choice {
    display: inline-block;
    padding: 0 8px;
    border: 1px solid color-mix(in srgb, var(--hue) 45%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--hue) 16%, transparent);
    font-size: 13px;
    line-height: 22px;
    white-space: nowrap;
  }
  .other {
    border-color: var(--line);
    background: var(--panel-2);
    color: var(--dim);
  }
</style>
