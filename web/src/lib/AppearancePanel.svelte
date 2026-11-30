<script lang="ts">
  import { untrack } from 'svelte';
  import {
    CASE_FROM,
    CASE_TO,
    DEFAULT_PROGRESS,
    progressProblem,
    sameAppearance,
    TRANSFORM_KINDS,
    transformationJson,
    type Appearance,
    type Progress,
    type Transformation,
  } from './appsettings';
  import IconPicker from './IconPicker.svelte';
  import { ArrowDown, ArrowUp, Check, Plus, X } from './icons';
  import { transformProblems } from './markdown';
  import { store } from './store.svelte';
  import TaskColours from './TaskColours.svelte';
  import UDA_ICON_SET from './udaIcons.json';

  /** There are edits not yet applied (the tab shows a dot). */
  let { ondirty }: { ondirty?: (dirty: boolean) => void } = $props();

  const saved = $derived(store.appearance);
  // What is typed: for each UDA shown as a bar, its min and max as text (so a half-typed number is not lost).
  type Draft = Record<string, { min: string; max: string }>;
  const toDraft = (a: Appearance): Draft =>
    Object.fromEntries(Object.entries(a.progress).map(([n, p]) => [n, { min: String(p.min), max: String(p.max) }]));
  let draft = $state<Draft>(untrack(() => toDraft(saved)));
  // The transformations as typed, each with a key of its own for the list.
  type RuleDraft = Transformation & { key: number };
  let nextKey = 0;
  const toRules = (a: Appearance): RuleDraft[] =>
    a.transformations.map((r) => ({ ...r, fields: [...r.fields], key: nextKey++ }));
  let rules = $state<RuleDraft[]>(untrack(() => toRules(saved)));
  let idFallback = $state(untrack(() => saved.idFallback));
  let cardIcons = $state(untrack(() => saved.cardIcons));
  // The icon chosen for each UDA ('' for none, so a picker has something to bind to).
  let udaIcons = $state<Record<string, string>>(untrack(() => ({ ...saved.udaIcons })));
  /** Every UDA the taskrc defines, and any with an icon saved that is not defined (any more), so it can be taken off. */
  const allUdas = $derived([
    ...new Set([...Object.values(store.config?.config.udas ?? {}).map((u) => u.name), ...Object.keys(udaIcons)]),
  ]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let done = $state(false);

  /** The numeric UDAs the taskrc defines, and any that are saved as bars but not defined (any more), so they can be turned off. */
  const names = $derived([
    ...new Set([
      ...Object.values(store.config?.config.udas ?? {})
        .filter((u) => u.type === 'numeric')
        .map((u) => u.name),
      ...Object.keys(draft),
    ]),
  ]);

  const range = (name: string): Progress => ({ min: Number(draft[name].min), max: Number(draft[name].max) });
  const problem = (name: string) => {
    const d = draft[name];
    if (!d) return null;
    if (d.min.trim() === '' || d.max.trim() === '') return 'min and max are needed';
    return progressProblem(range(name));
  };
  /** The string UDAs the taskrc defines: the fields a transformation may name besides the description and the notes. */
  const stringUdas = $derived(
    Object.values(store.config?.config.udas ?? {})
      .filter((u) => u.type === 'string')
      .map((u) => u.name),
  );
  /** The fields to offer a rule: the text fields, and any it names that are not (any more), so they can be taken off. */
  const fieldsOf = (r: RuleDraft) => [...new Set(['description', 'annotations', ...stringUdas, ...r.fields])];
  const current = $derived<Appearance>({
    progress: Object.fromEntries(Object.keys(draft).map((n) => [n, range(n)])),
    transformations: rules.map(({ key, ...r }) => transformationJson(r)),
    idFallback,
    cardIcons,
    udaIcons: Object.fromEntries(Object.entries(udaIcons).filter(([, icon]) => icon)),
  });
  // What the engine says is wrong with the rules (a pattern that does not compile, no fields, a field that is not text).
  const ruleProblems = $derived(transformProblems(current.transformations, stringUdas));
  const invalid = $derived(Object.keys(draft).some((n) => problem(n)) || ruleProblems.length > 0);
  const edited = $derived(!sameAppearance(current, saved));
  $effect(() => {
    ondirty?.(edited);
  });

  // Saved somewhere else (another tab, the file): follow it, unless there are edits here.
  let before = untrack(() => saved);
  $effect(() => {
    const now = saved;
    const untouched = sameAppearance(
      untrack(() => current),
      before,
    );
    const changed = !sameAppearance(now, before);
    before = now;
    if (changed && untouched) {
      draft = toDraft(now);
      rules = toRules(now);
      idFallback = now.idFallback;
      cardIcons = now.cardIcons;
      udaIcons = { ...now.udaIcons };
    }
  });

  function addRule() {
    done = false;
    rules.push({ match: '', replace: '', fields: ['description'], key: nextKey++ });
  }

  /** What the engine says is wrong with rule `i`, without the `transformation 2: ` it starts with. */
  const problemsOf = (i: number) =>
    ruleProblems.filter((p) => p.startsWith(`transformation ${i + 1}: `)).map((p) => p.slice(p.indexOf(': ') + 2));

  function moveRule(i: number, by: number) {
    done = false;
    const [r] = rules.splice(i, 1);
    rules.splice(i + by, 0, r);
  }

  function pickField(r: RuleDraft, field: string, on: boolean) {
    done = false;
    r.fields = on ? [...r.fields, field] : r.fields.filter((f) => f !== field);
  }

  function toggle(name: string, on: boolean) {
    done = false;
    if (on) draft[name] = { min: String(DEFAULT_PROGRESS.min), max: String(DEFAULT_PROGRESS.max) };
    else delete draft[name];
  }

  async function apply() {
    busy = true;
    error = null;
    done = false;
    try {
      await store.saveAppearance(current);
      done = true;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<section aria-label="Appearance settings">
  <TaskColours />

  <h2 class="next">Cards</h2>
  <label class="pick">
    <input type="checkbox" bind:checked={cardIcons} onchange={() => (done = false)} />
    <span>Icons in cards</span>
  </label>
  <p class="dim">
    A card (a kanban's, and a report's on the phone) shows Taskwarrior's fields by an icon, not their report label: a
    flag for the priority, a clock for <code>due</code>, and so on.
  </p>
  {#if cardIcons}
    <p class="dim">
      A UDA shows the icon chosen for it here, and one with none shows its label. The terminal app draws the same icon
      in its Nerd Font, or as a symbol.
    </p>
    <ul class="udas">
      {#each allUdas as name (name)}
        <li>
          <!-- A UDA with no icon has none in the map: the picker's value can't be bound to undefined. -->
          <IconPicker
            bind:value={() => udaIcons[name] ?? '', (v) => (udaIcons[name] = v)}
            label="Icon for {name}"
            only={UDA_ICON_SET}
          />
          <span class="name">{name}</span>
          {#if !udaIcons[name]}<span class="dim">its label</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  <h2 class="next">IDs</h2>
  <label class="pick">
    <input type="checkbox" bind:checked={idFallback} onchange={() => (done = false)} />
    <span>Fall back to UUID.short when ID is missing (e.g. completed or deleted)</span>
  </label>
  <p class="dim">
    Off, a task with no ID shows <code>-</code> in the ID column, as <code>task all</code> does. Either way the cell's tooltip,
    and copying it, give the whole uuid.
  </p>

  <h2 class="next">Progress bars</h2>
  <p class="dim">
    A numeric UDA shown as a bar in reports: empty at its minimum, full at its maximum. A value outside the range fills
    or empties the bar; a task with no value shows nothing. It is kept in this app's own
    <code>settings.json</code>, not in your taskrc.
  </p>
  {#if store.appSettings?.appearanceErrors.length}
    <p class="err" role="alert">{store.appSettings.appearanceErrors.join(' ')}</p>
  {/if}
  {#if names.length === 0}
    <p class="dim">No numeric UDAs yet. Define one in the taskrc (<code>uda.progress.type=numeric</code>).</p>
  {/if}
  <ul class="udas">
    {#each names as name (name)}
      {@const on = name in draft}
      <li>
        <label class="pick">
          <input type="checkbox" checked={on} onchange={(e) => toggle(name, e.currentTarget.checked)} />
          <span class="name">{name}</span>
        </label>
        {#if on}
          <label class="num">
            <span>min</span>
            <input type="number" step="any" bind:value={draft[name].min} oninput={() => (done = false)} />
          </label>
          <label class="num">
            <span>max</span>
            <input type="number" step="any" bind:value={draft[name].max} oninput={() => (done = false)} />
          </label>
          {#if problem(name)}<span class="err" role="alert">{problem(name)}</span>{/if}
        {/if}
      </li>
    {/each}
  </ul>

  <h2 class="next">Transformations</h2>
  <p class="dim">
    Change how a text field is shown before it is drawn as Markdown: <em>Find and replace</em> turns
    <code>BOR-23434</code> into a link (<em>Match</em> is a regular expression, <em>Replace</em> may use
    <code>$1</code> or <code>{'${name}'}</code>, and an icon, <code>:icon[ticket]</code>, from the set under Cards;
    <code>^$</code> fills in an empty field); <em>Change case</em> writes <code>in_progress</code> as
    <code>In Progress</code>; <em>Trim spaces</em>, <em>Cut short</em> and <em>Add before and after</em> do what they
    say. Each runs only on the fields ticked, and with a <em>Condition</em> (a Taskwarrior filter, such as
    <code>project:FUL</code>) only on the tasks it matches. They run in order, on what the one before left. Only how a
    field is shown changes: the task, filters and exports keep what you typed.
  </p>
  {#if rules.length}
    <ol class="rules" aria-label="Transformations">
      {#each rules as r, i (r.key)}
        {@const kind = r.kind ?? 'regex'}
        {@const problems = problemsOf(i)}
        <li>
          <fieldset class="rule" class:bad={problems.length > 0}>
            <legend>Transformation {i + 1}</legend>
            <div class="rule-head">
              <label class="field kind">
                <span>Kind</span>
                <select
                  value={kind}
                  aria-label="Kind of transformation {i + 1}"
                  onchange={(e) => {
                    r.kind = e.currentTarget.value as typeof r.kind;
                    r.from ??= 'any';
                    r.to ??= '';
                    r.prefix ??= '';
                    r.suffix ??= '';
                    done = false;
                  }}
                >
                  {#each TRANSFORM_KINDS as [k, label] (k)}<option value={k}>{label}</option>{/each}
                </select>
              </label>
              <div class="moves">
                <button
                  type="button"
                  class="ghost"
                  aria-label="Move up"
                  title="Move up"
                  disabled={i === 0}
                  onclick={() => moveRule(i, -1)}><ArrowUp size={15} /></button
                >
                <button
                  type="button"
                  class="ghost"
                  aria-label="Move down"
                  title="Move down"
                  disabled={i === rules.length - 1}
                  onclick={() => moveRule(i, 1)}><ArrowDown size={15} /></button
                >
                <button
                  type="button"
                  class="ghost"
                  aria-label="Remove transformation {i + 1}"
                  title="Remove"
                  onclick={() => ((rules = rules.filter((x) => x.key !== r.key)), (done = false))}
                  ><X size={15} /></button
                >
              </div>
            </div>
            <div class="grid">
              {#if kind === 'regex'}
                <label class="field">
                  <span>Match</span>
                  <input
                    class="mono"
                    bind:value={r.match}
                    oninput={() => (done = false)}
                    aria-label="Match"
                    placeholder="\b(BOR-\d+)\b"
                    spellcheck="false"
                    autocomplete="off"
                    autocapitalize="off"
                  />
                </label>
                <label class="field">
                  <span>Replace</span>
                  <input
                    class="mono"
                    bind:value={r.replace}
                    oninput={() => (done = false)}
                    aria-label="Replace"
                    placeholder="[$1](https://jira.example.com/browse/$1)"
                    spellcheck="false"
                    autocomplete="off"
                    autocapitalize="off"
                  />
                </label>
              {:else if kind === 'case'}
                <label class="field">
                  <span>From</span>
                  <select bind:value={r.from} onchange={() => (done = false)} aria-label="From">
                    {#each CASE_FROM as [k, label] (k)}<option value={k}>{label}</option>{/each}
                  </select>
                </label>
                <label class="field">
                  <span>To</span>
                  <select bind:value={r.to} onchange={() => (done = false)} aria-label="To">
                    <option value="" disabled>Choose…</option>
                    {#each CASE_TO as [k, label] (k)}<option value={k}>{label}</option>{/each}
                  </select>
                </label>
              {:else if kind === 'truncate'}
                <label class="field">
                  <span>Length (characters)</span>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    bind:value={r.length}
                    oninput={() => (done = false)}
                    aria-label="Length"
                    placeholder="40"
                  />
                </label>
              {:else if kind === 'affix'}
                <label class="field">
                  <span>Before</span>
                  <input
                    class="mono"
                    bind:value={r.prefix}
                    oninput={() => (done = false)}
                    aria-label="Prefix"
                    placeholder="**"
                    spellcheck="false"
                    autocomplete="off"
                  />
                </label>
                <label class="field">
                  <span>After</span>
                  <input
                    class="mono"
                    bind:value={r.suffix}
                    oninput={() => (done = false)}
                    aria-label="Suffix"
                    placeholder="**"
                    spellcheck="false"
                    autocomplete="off"
                  />
                </label>
              {/if}
            </div>
            <div class="field">
              <span>Fields</span>
              <div class="fields" role="group" aria-label="Fields for transformation {i + 1}">
                {#each fieldsOf(r) as f (f)}
                  <label class="pick">
                    <input
                      type="checkbox"
                      checked={r.fields.includes(f)}
                      onchange={(e) => pickField(r, f, e.currentTarget.checked)}
                    />
                    <span class="name">{f}</span>
                  </label>
                {/each}
              </div>
            </div>
            <label class="field">
              <span>Condition</span>
              <input
                class="mono"
                bind:value={r.condition}
                oninput={() => (done = false)}
                aria-label="Condition for transformation {i + 1}"
                placeholder="A filter, such as project:FUL (empty: every task)"
                spellcheck="false"
                autocomplete="off"
                autocapitalize="off"
              />
            </label>
            {#if problems.length}
              <ul class="err" role="alert">
                {#each problems as p, j (j)}<li>{p}</li>{/each}
              </ul>
            {/if}
          </fieldset>
        </li>
      {/each}
    </ol>
  {:else}
    <p class="dim">No transformations yet.</p>
  {/if}
  {#if store.conditionErrors.length}
    <ul class="err" role="alert">
      {#each store.conditionErrors as p, i (i)}<li>{p}</li>{/each}
    </ul>
  {/if}
  <button type="button" class="btn add" onclick={addRule}><Plus size={14} /> Add a transformation</button>

  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <div class="row">
    <button class="primary" onclick={apply} disabled={busy || !edited || invalid}>Apply</button>
    {#if done}<span class="ok"><Check size={14} /> Saved</span>{/if}
  </div>
</section>

<style>
  h2 {
    font-size: 16px;
    margin: 0 0 10px;
  }
  h2.next {
    margin-top: 28px;
    padding-top: 20px;
    border-top: 1px solid var(--line);
  }
  .rules {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .rules > li {
    display: block;
  }
  .rule {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    padding: 8px 14px 14px;
    margin: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .rule.bad {
    border-color: var(--err);
  }
  legend {
    font-weight: 600;
    font-size: 13px;
    padding: 0 6px;
  }
  .rule-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .moves {
    display: flex;
    gap: 2px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 8px 12px;
  }
  .grid:empty {
    display: none;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .field > span {
    font-size: 12px;
    color: var(--dim);
  }
  .field > input,
  .field > select {
    width: 100%;
    background: var(--bg);
  }
  .field.kind {
    min-width: 200px;
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
  }
  .fields .pick {
    min-width: 0;
  }
  .rule ul.err {
    margin: 0;
  }
  .add {
    margin-bottom: 16px;
  }
  ul.err {
    margin: 0 0 12px;
    padding-left: 20px;
  }
  .udas {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .udas li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }
  .pick {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 140px;
  }
  .name {
    font-family: var(--mono, monospace);
  }
  .num {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--dim);
  }
  .num input {
    width: 90px;
    font-size: 14px;
    color: var(--text);
  }
</style>
