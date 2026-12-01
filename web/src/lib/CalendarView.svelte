<script lang="ts">
  import { formatFor } from './dateformat';
  import { formatMoment } from './dates';
  import ReportTable from './ReportTable.svelte';
  import { store, type Entry } from './store.svelte';
  import type { CalendarDay, CalendarMonth, CalendarResult } from './types';

  /** `calendar`: months laid out the way `task calendar` prints them, drawn rather than typed. */
  let { result, entry = null }: { result: CalendarResult; entry?: Entry | null } = $props();

  const settings = $derived(store.config?.config.settings);
  const dateFmt = $derived(formatFor('report', settings));
  const pad = (n: number) => String(n).padStart(2, '0');

  // A click on a day with something due shows those tasks in the Tasks view, always in the built-in
  // `list` report (the report in focus might filter or order them differently, or not exist any more).
  // A tap on a holiday says which holiday it is (hovering does too, but a phone cannot hover). On a day that also has something
  // due that is the first tap, and the tasks open on the next; a holiday with nothing due is shown, and hidden by the next.
  let picked = $state<{ at: string; label: string; names: string[]; tasks: boolean } | null>(null);

  function show(m: CalendarMonth, d: CalendarDay) {
    const tasks = !!(d.due || d.scheduled);
    const names = d.holidays ?? [];
    const day = `${m.year}-${pad(m.month)}-${pad(d.day)}`;
    if (names.length && picked?.at !== day) {
      picked = { at: day, label: `${m.name} ${d.day}`, names, tasks };
      return;
    }
    picked = null;
    if (tasks) store.focusReport(store.calendarReport, [d.due ? `due:${day}` : `scheduled:${day}`]);
  }

  function describe(m: CalendarMonth, d: CalendarDay): string {
    const bits: string[] = [];
    if (d.today) bits.push('today');
    if (d.holiday) bits.push(d.holidays?.length ? d.holidays.join(', ') : 'holiday');
    if (d.due === 'overdue') bits.push('overdue');
    if (d.due === 'due-today') bits.push('due later today');
    if (d.due === 'due') bits.push('something is due');
    if (d.scheduled) bits.push('scheduled');
    return `${m.name} ${d.day}${bits.length ? ': ' + bits.join(', ') : ''}`;
  }
</script>

<div class="months">
  {#each result.months as m (m.year * 100 + m.month)}
    <section class="month" aria-label="{m.name} {m.year}">
      <h4>{m.name} {m.year}</h4>
      <table>
        <thead>
          <tr>
            {#if result.week_numbers}<th class="wk" aria-label="Week"></th>{/if}
            {#each result.weekdays as w, _i (_i)}<th>{w}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each m.weeks as week, _i (_i)}
            <tr>
              {#if result.week_numbers}<td class="wk">{week.number ?? ''}</td>{/if}
              {#each week.days as d, _i (_i)}
                {#if d}
                  {@const clickable = !!(d.due || d.scheduled || d.holidays?.length)}
                  <td
                    class="day"
                    class:today={d.today}
                    class:weekend={d.weekend}
                    class:holiday={d.holiday}
                    class:scheduled={d.scheduled}
                    class:clickable
                    data-due={d.due}
                    title={describe(m, d)}
                  >
                    {#if clickable}
                      <button type="button" class="cell" onclick={() => show(m, d)} aria-label={describe(m, d)}
                        >{d.day}</button
                      >
                    {:else}
                      <span class="cell">{d.day}</span>
                    {/if}
                  </td>
                {:else}
                  <td class="empty"></td>
                {/if}
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/each}
</div>

{#if picked}
  <p class="picked" role="status">
    <strong>{picked.label}</strong>: {picked.names.join(', ')}{#if picked.tasks}
      <span class="dim"> · tap the day again for what is due</span>{/if}
  </p>
{/if}

{#if result.legend}
  <p class="legend dim" aria-label="Legend">
    <span class="key lg-today">today</span>
    <span class="key lg-weekend">weekend</span>
    {#if result.due_colours}
      <span class="key lg-due">due</span>
      <span class="key lg-duetoday">due today</span>
      <span class="key lg-overdue">overdue</span>
      <span class="key lg-scheduled">scheduled</span>
    {/if}
    {#if result.holiday_colours}<span class="key lg-holiday">holiday</span>{/if}
    {#if result.week_numbers}<span class="key lg-week">week number</span>{/if}
  </p>
{/if}

{#if result.holidays}
  <h4 class="sub">Holidays</h4>
  {#if result.holidays.length === 0}
    <p class="dim">No holidays in these months.</p>
  {:else}
    <table class="holidays">
      <thead><tr><th>Date</th><th>Holiday</th></tr></thead>
      <tbody>
        {#each result.holidays as h, _i (_i)}
          <tr><td>{formatMoment(h.date, undefined, dateFmt)}</td><td>{h.name}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
{/if}

{#if result.details}
  <h4 class="sub">Due in these months</h4>
  {#if result.details.rows.length === 0}
    <p class="dim">Nothing is due in these months.</p>
  {:else}
    <ReportTable result={result.details} {entry} />
  {/if}
{/if}

<style>
  .months {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17.5rem, 1fr));
    gap: 18px 24px;
    margin: 8px 0 12px;
  }
  h4 {
    margin: 0 0 6px;
    text-align: center;
    font-size: 15px;
  }
  h4.sub {
    text-align: left;
    margin: 16px 0 6px;
  }
  table {
    border-collapse: collapse;
    width: 100%;
    table-layout: fixed;
  }
  th {
    color: var(--dim);
    font-weight: 500;
    font-size: 12px;
    padding: 2px 0 4px;
    text-align: center;
  }
  td {
    padding: 1px;
    text-align: center;
  }
  .wk {
    width: 2.2em;
    color: var(--cc-calendar-weeknumber-fg, var(--dim));
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
  }
  .cell {
    display: block;
    width: 100%;
    padding: 4px 0;
    border-radius: 6px;
    border: 0;
    background: transparent;
    font: inherit;
    font-variant-numeric: tabular-nums;
    color: inherit;
    line-height: 1.3;
  }
  button.cell {
    cursor: pointer;
  }
  button.cell:hover {
    outline: 1px solid var(--accent);
  }
  /* Each state takes its colour from `color.calendar.*` (set on the page by App.svelte from chartProps); without one, it is left plain. */
  .weekend .cell {
    color: var(--cc-calendar-weekend-fg, var(--dim));
    background: var(--cc-calendar-weekend-bg, transparent);
  }
  .holiday .cell {
    color: var(--cc-calendar-holiday-fg, var(--text));
    background: var(--cc-calendar-holiday-bg, transparent);
    font-weight: var(--cc-calendar-holiday-w, inherit);
  }
  .scheduled .cell {
    color: var(--cc-calendar-scheduled-fg, inherit);
    background: var(--cc-calendar-scheduled-bg, transparent);
    font-weight: var(--cc-calendar-scheduled-w, inherit);
  }
  td[data-due='due'] .cell {
    color: var(--cc-calendar-due-fg, var(--text));
    background: var(--cc-calendar-due-bg, transparent);
    font-weight: var(--cc-calendar-due-w, 600);
  }
  td[data-due='due-today'] .cell {
    color: var(--cc-calendar-due-today-fg, var(--text));
    background: var(--cc-calendar-due-today-bg, transparent);
    font-weight: var(--cc-calendar-due-today-w, 600);
  }
  td[data-due='overdue'] .cell {
    color: var(--cc-calendar-overdue-fg, var(--text));
    background: var(--cc-calendar-overdue-bg, transparent);
    font-weight: var(--cc-calendar-overdue-w, 600);
  }
  .today .cell {
    color: var(--cc-calendar-today-fg, inherit);
    background: var(--cc-calendar-today-bg, transparent);
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    font-weight: 700;
  }

  .picked {
    margin: 6px 0 0;
    font-size: 13.5px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    font-size: 12.5px;
    margin: 6px 0 0;
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .key::before {
    content: '';
    width: 14px;
    height: 14px;
    border-radius: 4px;
    border: 1px solid var(--line);
  }
  .lg-today::before {
    background: var(--cc-calendar-today-bg, transparent);
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    border: 0;
  }
  .lg-weekend::before {
    background: var(--cc-calendar-weekend-bg, var(--panel-2));
  }
  .lg-due::before {
    background: var(--cc-calendar-due-bg, transparent);
  }
  .lg-duetoday::before {
    background: var(--cc-calendar-due-today-bg, transparent);
  }
  .lg-overdue::before {
    background: var(--cc-calendar-overdue-bg, transparent);
  }
  .lg-scheduled::before {
    background: var(--cc-calendar-scheduled-bg, transparent);
  }
  .lg-holiday::before {
    background: var(--cc-calendar-holiday-bg, transparent);
  }
  .lg-week::before {
    display: none;
  }
  .holidays {
    max-width: 520px;
    table-layout: auto;
  }
  .holidays th,
  .holidays td {
    text-align: left;
    padding: 3px 18px 3px 0;
  }
</style>
