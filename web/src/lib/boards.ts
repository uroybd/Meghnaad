// Boards: named pages of sections (a number, a table or a chart each) on a 12-column grid, kept in `settings.json` under
// `boards`. What a board file means (which sections are valid, where each sits, the numbers a section shows) is the
// engine's (`tc_core::board`, through src/engine/helpers.ts), which every front end shares; this file asks it and runs
// the commands that give it tasks. A section's data is `<filter> export`, Taskwarrior's own JSON, so nothing here reads
// the replica.

import { callHelper } from '../engine/helpers';
import { defaultSeriesName } from './colors';
import { runCli, tzOffsetSeconds } from './api';
import { splitWords } from './cmdline';
import { TASKWARRIOR_DEFAULT_COMMAND } from './reportList';
import type { CliResponse, CliResult } from './types';

export const COLUMNS = 12;
/** The narrowest a section may be, in the 12 columns (one column of a phone's six or four). */
export const MIN_WIDTH = 2;
/** The height of one grid row, in pixels. */
export const ROW_PX = 56;
/** The gap between sections, in pixels. */
export const GAP_PX = 12;

export type SectionType =
  'number' | 'table' | 'bar' | 'line' | 'area' | 'pie' | 'donut' | 'radar' | 'polar' | 'heatmap';
export type Fn = 'count' | 'sum' | 'avg' | 'min' | 'max';
export type Step = 'day' | 'week' | 'month' | 'quarter' | 'year';

export interface Measure {
  fn: Fn;
  /** What to add up or compare; `count` counts tasks and needs none. */
  field?: string;
}

/** One of the two: the value of an attribute, or a date cut into days, weeks, months, quarters or years. */
export interface By {
  field?: string;
  /**
   * `step` may be a date range's largest group (`$week.lg_group.name`), which is worked out when the board is drawn. With a
   * `range` the axis is that range's periods, whatever the tasks are: the name of one of the board's ranges, or two dates of the
   * chart's own.
   */
  time?: { field: string; step: Step | string; range?: AxisRange };
  /** Groups the board writes, as Chart.js has labels: a pie of these is a slice for each, in their order. */
  groups?: WrittenGroup[];
}

/** A group of a chart the board writes: its label, and the filter that picks its tasks (with each series' own). */
export interface WrittenGroup {
  label: string;
  filter?: string;
  /** A Taskwarrior colour name (`red`, `bright blue`), drawn in the page's palette, or `#rrggbb`. */
  color?: string;
  /** Its tasks are not picked by the section's filter. */
  ignoreSectionFilter?: boolean;
  /** Its tasks are not picked by the board's filter. */
  ignoreBoardFilter?: boolean;
}

/** The range a chart's date axis covers: a board range by its name, or two dates written as a range's are. */
export type AxisRange = string | { start: string; end: string };

/** The part of a date a heatmap's row is: it comes round again, so a week by weekday is the grid of commits on GitHub. */
export type RowPart = 'weekday' | 'hour' | 'monthday' | 'month';

/** What a chart is stacked by: a field, and which of its values are shown. */
export interface StackBy {
  field: string;
  only?: string[];
  except?: string[];
}

/** A heatmap's rows: one of the two, the value of an attribute or a part of a date. */
export interface Rows {
  field?: string;
  time?: { field: string; part: RowPart };
}

export const ROW_PARTS: { id: RowPart; label: string }[] = [
  { id: 'weekday', label: 'The weekday of a date' },
  { id: 'hour', label: 'The hour of a date' },
  { id: 'monthday', label: 'The day of the month of a date' },
  { id: 'month', label: 'The month of a date' },
];

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * One series of a chart, as Chart.js has a dataset: a label, and what it is of. Its filter is added to the board's and the
 * section's, its measure is the section's when it has none, and its colour is the chart's own when it has none.
 */
export interface Series {
  label: string;
  filter?: string;
  measure?: Measure;
  /** A Taskwarrior colour name (`red`, `bright blue`), drawn in the page's palette, or `#rrggbb`. */
  color?: string;
  /** Count the tasks in a state as of the end of each period, not what happened in it. */
  span?: Span;
  /** Its tasks are not picked by the section's filter. */
  ignoreSectionFilter?: boolean;
  /** Its tasks are not picked by the board's filter. */
  ignoreBoardFilter?: boolean;
}

/**
 * A state as of the end of each period, as `task burndown` counts them: a task is in it while it has `from` and has not `to`
 * and has not `unless` yet.
 */
export interface Span {
  from: string;
  to?: string;
  unless?: string;
}

/** The states of `task burndown`, and how a span writes each. */
export const SPAN_PRESETS: { id: string; label: string; span: Span }[] = [
  { id: 'pending', label: 'Pending at the end of each period', span: { from: 'entry', to: 'end', unless: 'start' } },
  { id: 'started', label: 'Started at the end of each period', span: { from: 'start', to: 'end' } },
  { id: 'done', label: 'Done by the end of each period (adds up)', span: { from: 'end' } },
];

/** The span in words: "from entry until end, unless start has passed". */
export function describeSpan(span: Span): string {
  const to = span.to ? ` until ${span.to}` : '';
  const unless = span.unless ? `, unless ${span.unless} has passed` : '';
  return `open at the end of each period, from ${span.from}${to}${unless}`;
}

export interface Section extends Rect {
  id: string;
  title: string;
  type: SectionType;
  /** A table shows this report's columns. */
  report?: string;
  filter?: string;
  /** Ask about this section's own tasks only: the board's filter is not added. */
  ignoreBoardFilter?: boolean;
  measure: Measure;
  by?: By;
  /**
   * A heatmap's rows (`by` is its columns, the measure the strength of a cell): a series is then a colour, a grid of its own or,
   * stacked, added into one. None: a row for each series.
   */
  rows?: Rows;
  /** A chart's series; none is one series, the section's own measure. */
  series?: Series[];
  /**
   * A bar, line or area chart's series made from a field: one for each of its values, with only those in `only` (when it has
   * some) and none in `except`. It is stacked unless `stacked` is false.
   */
  stackBy?: StackBy;
  /** The series are piled on each other (bars) or added up (lines), not side by side. */
  stacked?: boolean;
  /** `value-`, `value+`, `key+` or `key-`: how the groups of a chart are ordered. A date is in time order by default. */
  sort?: string;
  /** Keep this many groups, after sorting. */
  limit?: number | string;
  /** A chart by the value of an attribute shows only these groups (none: all), before it is ordered and kept. */
  only?: string[];
  /** A chart by the value of an attribute leaves these groups out, before it is ordered and kept. */
  except?: string[];
}

/** A named pair of dates any filter on the board can use: `$name.start` and `$name.end`. Each is a date as Taskwarrior reads one. */
export interface DateRange {
  name: string;
  start: string;
  end: string;
}

/**
 * What a control holds, by its kind (`tc_core::board::controls`). A filter on the board uses it as `$name`: a date range as
 * `$name.start` and `$name.end`, a number range as `$name.min` and `$name.max`, a selection as its values (the term it is
 * in written for each, joined: `project:$p` is `( project:A or project:B )`), and a switch as its text for on or off.
 */
export type ControlKind =
  | { type: 'daterange'; start: string; end: string }
  | { type: 'date'; value: string }
  | { type: 'number'; value: string }
  | { type: 'numrange'; min: string; max: string }
  | {
      type: 'select';
      /** `project`, `tags` or the name of a UDA with values. */
      source: string;
      multiple?: boolean;
      /** The choices include the values only completed tasks have. */
      completed?: boolean;
      values?: string[];
      /** What goes between the values: `or` (none), `and`, `xor`, or any text, which joins them inside the term. */
      join?: string;
      /** An expression of values (`a and (b or c)`) typed in place of picking, which then takes their place. */
      expr?: string;
      /** The page offers the field to type in first, rather than the choices. */
      typed?: boolean;
    }
  | { type: 'boolean'; on?: string; off?: string; value?: boolean };

export type ControlType = ControlKind['type'];

/** A named value set above the board; `label` is what the page shows (any text), the name what a filter writes. */
export type Control = { name: string; label?: string } & ControlKind;

/** The values of a control as they are set on the page, over the board's own. */
export interface ControlValue {
  start?: string;
  end?: string;
  value?: string | boolean;
  min?: string;
  max?: string;
  values?: string[];
  expr?: string;
}

export const CONTROL_TYPES: { id: ControlType; label: string }[] = [
  { id: 'daterange', label: 'Date range' },
  { id: 'date', label: 'Date' },
  { id: 'number', label: 'Number' },
  { id: 'numrange', label: 'Number range' },
  { id: 'select', label: 'Selection' },
  { id: 'boolean', label: 'Switch' },
];

/** A control worked out for now: a date range's two moments, a date's one (`start`), or why it cannot be. */
export interface ResolvedRange {
  name: string;
  start?: number;
  end?: number;
  error?: string;
}

export interface Board {
  id: string;
  name: string;
  description?: string;
  /** Added to every section's filter. */
  filter?: string;
  controls?: Control[];
  sections: Section[];
}

export interface Group {
  /** The value grouped by; for a date, the first second of the period. */
  key: string;
  label: string;
  /** Nothing to measure in the group, as opposed to zero. */
  value: number | null;
  /** The tasks in the group. */
  count: number;
}

export interface Answer {
  unit: 'number' | 'duration';
  total: number | null;
  tasks: number;
  groups: Group[];
}

/** A place on a chart's axis: a value of the attribute, or a period. */
export interface ChartLabel {
  key: string;
  label: string;
}

/** One series' value at each label (`null`: nothing to measure there) and the tasks behind each. */
export interface Dataset {
  label: string;
  data: (number | null)[];
  counts: number[];
  total: number | null;
  tasks: number;
  /** Stacked into one in a heatmap: what each series had at each label, in the series' order (`data` is their sum). */
  parts?: { label: string; data: (number | null)[] }[];
}

/** What a chart draws, in Chart.js's shape: the labels along the axis and a dataset for each series. */
export interface Chart {
  /** A heatmap's grid: the series it is of. */
  label?: string;
  unit: 'number' | 'duration';
  labels: ChartLabel[];
  datasets: Dataset[];
}

export interface Cell extends Rect {
  id: string;
  /** A table or a chart: a phone gives it half a row or a whole one, not its share of a quarter. */
  wide?: boolean;
}

export interface Normalized {
  boards: Board[];
  errors: string[];
}

export const SECTION_TYPES: { id: SectionType; label: string }[] = [
  { id: 'number', label: 'Number' },
  { id: 'bar', label: 'Bar chart' },
  { id: 'line', label: 'Line chart' },
  { id: 'area', label: 'Area chart' },
  { id: 'pie', label: 'Pie chart' },
  { id: 'donut', label: 'Donut chart' },
  { id: 'radar', label: 'Radar chart' },
  { id: 'polar', label: 'Polar area chart' },
  { id: 'heatmap', label: 'Heatmap' },
  { id: 'table', label: 'Table' },
];

export const FNS: { id: Fn; label: string }[] = [
  { id: 'count', label: 'Count of tasks' },
  { id: 'sum', label: 'Sum of' },
  { id: 'avg', label: 'Average of' },
  { id: 'min', label: 'Smallest' },
  { id: 'max', label: 'Largest' },
];

export const STEPS: Step[] = ['day', 'week', 'month', 'quarter', 'year'];

/** The boards in a saved `boards` value: the valid ones, tidied, and a line for everything dropped. */
export function normalizeBoards(value: unknown): Normalized {
  return callHelper<Normalized>('board_normalize', value);
}

export const cellOf = (s: Rect & { id: string; type?: string }): Cell => ({
  id: s.id,
  x: s.x,
  y: s.y,
  w: s.w,
  h: s.h,
  ...(s.type && s.type !== 'number' ? { wide: true } : {}),
});
export const cellsOf = (sections: Section[]): Cell[] => sections.map(cellOf);

/** `sections` with the places in `cells` (matched by id). */
export function withCells(sections: Section[], cells: Cell[]): Section[] {
  const at = new Map(cells.map((c) => [c.id, c]));
  return sections.map((s) => {
    const c = at.get(s.id);
    return c ? { ...s, x: c.x, y: c.y, w: c.w, h: c.h } : s;
  });
}

/** `id` at `rect`, what it overlaps pushed down, everything floated up. */
export function place(sections: Section[], id: string, rect: Rect): Section[] {
  return withCells(sections, callHelper<Cell[]>('board_place', cellsOf(sections), id, rect));
}

/** One keyboard step: `id` moved by `dx` columns and `dy` rows. */
export function moveBy(sections: Section[], id: string, dx: number, dy: number): Section[] {
  return withCells(sections, callHelper<Cell[]>('board_move_by', cellsOf(sections), id, dx, dy));
}

/** One keyboard step: `id` wider by `dw` columns and taller by `dh` rows. */
export function resizeBy(sections: Section[], id: string, dw: number, dh: number): Section[] {
  return withCells(sections, callHelper<Cell[]>('board_resize_by', cellsOf(sections), id, dw, dh));
}

/** Everything floated up to the first free row. */
export function compact(sections: Section[]): Section[] {
  return withCells(sections, callHelper<Cell[]>('board_compact', cellsOf(sections)));
}

/** The ids in the order a narrow screen shows them: top to bottom, left to right. */
export function stackOrder(sections: Section[]): string[] {
  return callHelper<string[]>('board_stack', cellsOf(sections));
}

/** Where a new section of this size goes. */
export function firstFree(sections: Section[], w: number, h: number): Rect {
  return callHelper<Rect>('board_first_free', cellsOf(sections), w, h);
}

/** The sections in the order a narrow screen shows them. */
export function stacked(sections: Section[]): Section[] {
  const by = new Map(sections.map((s) => [s.id, s]));
  return stackOrder(sections).flatMap((id) => by.get(id) ?? []);
}

/**
 * `id` one place earlier (-1) or later (1) in the reading order. The sections keep their widths and are laid out again in the
 * new order, so it holds on the 12 columns as on a phone.
 */
export function reorder(sections: Section[], id: string, delta: -1 | 1): Section[] {
  return withCells(sections, callHelper<Cell[]>('board_reorder', cellsOf(sections), id, delta));
}

/** The columns a screen of this width (in pixels) has: 12, or 6, or 4 on a narrow one. */
export const columnsFor = (narrow: boolean, small: boolean) => (narrow ? (small ? 4 : 6) : COLUMNS);

/** The sections in reading order, placed on a screen of `cols` columns (`x` and `w` are that screen's columns). */
export function flowed(sections: Section[], cols: number): Section[] {
  const by = new Map(sections.map((s) => [s.id, s]));
  return callHelper<Cell[]>('board_flow', cellsOf(sections), cols).flatMap((c) => {
    const s = by.get(c.id);
    return s ? [{ ...s, x: c.x, y: c.y, w: c.w, h: c.h }] : [];
  });
}

/** One step of resizing `id` on a screen of `cols` columns: `dcols` of its columns wider, `dh` rows taller. */
export function resizeFlow(sections: Section[], id: string, cols: number, dcols: number, dh: number): Section[] {
  return withCells(sections, callHelper<Cell[]>('board_resize_flow', cellsOf(sections), id, cols, dcols, dh));
}

/** A board's slug is one lower case word: letters a to z, digits, `-` and `_`, up to 40 of them. */
export const SLUG = /^[a-z0-9_-]{1,40}$/;

/**
 * Why `slug` cannot be the address of the board being edited, or null. `others` are the slugs of the other boards, which it
 * must not be the same as.
 */
export function slugProblem(slug: string, others: Iterable<string>): string | null {
  if (!slug) return 'needs an address';
  if (!SLUG.test(slug)) return 'an address is lower case letters a to z, digits, - and _, up to 40';
  for (const o of others) if (o === slug) return `there is already a board at /board/${slug}`;
  return null;
}

/** An id built from `base` that is not in `taken`: `weekly`, `weekly-2`, … */
export function freshId(base: string, taken: Iterable<string>): string {
  const used = new Set(taken);
  const stem =
    base
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 30) || 'board';
  if (!used.has(stem)) return stem;
  for (let n = 2; ; n++) if (!used.has(`${stem}-${n}`)) return `${stem}-${n}`;
}

const DEFAULT_SIZE: Record<SectionType, { w: number; h: number }> = {
  number: { w: 3, h: 2 },
  bar: { w: 6, h: 5 },
  line: { w: 6, h: 5 },
  area: { w: 6, h: 5 },
  pie: { w: 4, h: 5 },
  donut: { w: 4, h: 5 },
  radar: { w: 4, h: 5 },
  polar: { w: 4, h: 5 },
  heatmap: { w: 6, h: 5 },
  table: { w: 12, h: 6 },
};

/** A new section of this type, in the first free place. */
export function newSection(board: Board, type: SectionType): Section {
  const { w, h } = DEFAULT_SIZE[type];
  const label = SECTION_TYPES.find((t) => t.id === type)?.label ?? type;
  const base: Section = {
    id: freshId(
      type,
      board.sections.map((s) => s.id),
    ),
    title: label,
    ...firstFree(board.sections, w, h),
    type,
    measure: { fn: 'count' },
  };
  if (type === 'line' || type === 'area') base.by = { time: { field: 'entry', step: 'week' } };
  else if (type === 'heatmap') {
    // A column for each week and a row for each weekday, as strong as the tasks added then.
    base.by = { time: { field: 'entry', step: 'week' } };
    base.rows = { time: { field: 'entry', part: 'weekday' } };
  } else if (type !== 'number' && type !== 'table') base.by = { field: 'project' };
  // A table without a report of its own runs the default one (`default.command`'s), so none is written in.
  return base;
}

/** A copy that shares nothing with the original (a board or section may be a reactive proxy, which a clone refuses). */
const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value));

/**
 * `series` with the one at `i` moved `delta` places. The order is the order of stacking: the first is at the bottom, the next on it.
 * A series with no colour of its own has the colour its place gives it, so one that changes places keeps the colour it had.
 */
export function moveSeries(series: Series[], i: number, delta: number): Series[] {
  const j = i + delta;
  if (i === j || i < 0 || j < 0 || i >= series.length || j >= series.length) return series;
  const kept = series.map((x, k) => (x.color || (k !== i && k !== j) ? x : { ...x, color: defaultSeriesName(k) }));
  [kept[i], kept[j]] = [kept[j], kept[i]];
  return kept;
}

/** A copy of `section`, in the first free place of `board`, with an id and a title of its own. */
export function copySection(board: Board, section: Section): Section {
  const { w, h } = section;
  return {
    ...clone(section),
    id: freshId(
      section.id.replace(/-\d+$/, ''),
      board.sections.map((s) => s.id),
    ),
    title: section.title ? `${section.title} copy` : '',
    ...firstFree(board.sections, w, h),
  };
}

/** A copy of `board` with a name and an address of its own. */
export function copyBoard(board: Board, boards: Board[]): Board {
  const name = `${board.name} copy`;
  return {
    ...clone(board),
    id: freshId(
      name,
      boards.map((b) => b.id),
    ),
    name,
  };
}

export function newBoard(name: string, boards: Board[]): Board {
  return {
    id: freshId(
      name,
      boards.map((b) => b.id),
    ),
    name: name.trim(),
    sections: [],
  };
}

/**
 * The filter a section runs: the board's (unless the section ignores it), then its own, then a series', each in parentheses
 * so an `or` in one cannot leak into the next.
 */
export function effectiveFilter(board: Board, section: Section, series?: Series, group?: WrittenGroup): string {
  const noBoard = section.ignoreBoardFilter || series?.ignoreBoardFilter || group?.ignoreBoardFilter;
  const noSection = series?.ignoreSectionFilter || group?.ignoreSectionFilter;
  return [noBoard ? undefined : board.filter, noSection ? undefined : section.filter, series?.filter, group?.filter]
    .map((f) => f?.trim())
    .filter((f): f is string => !!f)
    .map((f) => `( ${f} )`)
    .join(' ');
}

/** A range's name as a label: `sprint_week` is `Sprint week`. The name itself is what a filter writes. */
export function rangeLabel(name: string): string {
  const words = name.replace(/_+/g, ' ').trim();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** What the page calls a control: its label, or its name as one. */
export const controlLabel = (c: { name: string; label?: string }): string => c.label?.trim() || rangeLabel(c.name);

/** The date ranges among a board's controls. */
export const dateRanges = (controls: Control[] | undefined): (Control & { type: 'daterange' })[] =>
  (controls ?? []).filter((c): c is Control & { type: 'daterange' } => c.type === 'daterange');

/** What each control is right now, worked out in the page's zone and week: a range's moments, a date's, or why not. */
export function resolveControls(controls: Control[], zone: Zone): ResolvedRange[] {
  return controls.length ? callHelper<ResolvedRange[]>('board_controls', controls, zone) : [];
}

/** What these date ranges are right now. */
export function resolveRanges(ranges: DateRange[], zone: Zone): ResolvedRange[] {
  return resolveControls(
    ranges.map((r) => ({ ...r, type: 'daterange' as const })),
    zone,
  );
}

/** `filter` with every control it names (`$proj`, `$week.start`) written as what it is now; throws why it cannot be. */
export function substituteControls(filter: string, controls: Control[], zone: Zone): string {
  if (!filter.includes('$')) return filter;
  const got = callHelper<{ filter: string } | { message: string }>('board_substitute', filter, controls, zone);
  if ('message' in got) throw new Error(got.message);
  return got.filter;
}

/** How many groups a chart keeps, worked out now: a number, or the count of a date range (`$week.day_count`); null for all. Throws why not. */
export function keepOf(limit: number | string | undefined, controls: Control[], zone: Zone): number | null {
  if (limit === undefined || typeof limit === 'number') return limit || null;
  const got = callHelper<{ limit: number | null } | { message: string }>('board_limit', limit, controls, zone);
  if ('message' in got) throw new Error(got.message);
  return got.limit;
}

/**
 * What the largest group of each date range is right now (`day`, `week`, `month` or `year`: the largest step that gives at
 * least two whole periods), by the range's name; none for a range that cannot be worked out.
 */
export function largestGroups(controls: Control[], zone: Zone): Record<string, string> {
  const out: Record<string, string> = {};
  for (const r of dateRanges(controls)) {
    try {
      out[r.name] = substituteControls(`$${r.name}.lg_group.name`, controls, zone);
    } catch {
      // A range that is not one yet has no group.
    }
  }
  return out;
}

/** The grouping with a step written as a range's largest group worked out. */
export function resolveBy(by: By | undefined, controls: Control[], zone: Zone): By | undefined {
  if (!by?.time || !by.time.step.startsWith('$')) return by;
  return { time: { ...by.time, step: substituteControls(by.time.step, controls, zone) } };
}

/** The board as it is looked at: with the filter and the control values set on the page, where there are some. */
export function viewed(
  board: Board,
  filter: string | undefined,
  values: Record<string, ControlValue> | undefined,
): Board {
  return {
    ...board,
    filter: filter ?? board.filter,
    ...(board.controls ? { controls: board.controls.map((c) => ({ ...c, ...values?.[c.name] }) as Control) } : {}),
  };
}

/** The values a control has, without its name, label and settings: what the page can set over the board's own. */
export function valueOf(c: Control): ControlValue {
  switch (c.type) {
    case 'daterange':
      return { start: c.start, end: c.end };
    case 'date':
    case 'number':
      return { value: c.value };
    case 'numrange':
      return { min: c.min, max: c.max };
    case 'select':
      return { values: c.values ?? [], expr: c.expr || undefined };
    case 'boolean':
      return { value: !!c.value };
  }
}

/**
 * What is picked in a selection as an expression to type on from, when its join is an operator a filter reads (`a or b`);
 * otherwise nothing, for there is no expression that says it.
 */
export function exprOf(c: Control): string | undefined {
  if (c.type !== 'select' || !c.values?.length) return undefined;
  const join = (c.join ?? 'or').trim();
  if (!['and', 'or', 'xor'].includes(join)) return undefined;
  const quoted = (v: string) =>
    !/[\s()'"]/.test(v) && !['and', 'or', 'xor'].includes(v) ? v : v.includes("'") ? `"${v}"` : `'${v}'`;
  return c.values.map(quoted).join(` ${join} `);
}

/** A new control of a kind, with values that work at once. */
export function newControl(type: ControlType, name: string): Control {
  switch (type) {
    case 'daterange':
      return { name, type, start: 'sow', end: 'eow' };
    case 'date':
      return { name, type, value: 'eod' };
    case 'number':
      return { name, type, value: '0' };
    case 'numrange':
      return { name, type, min: '0', max: '10' };
    case 'select':
      return { name, type, source: 'project' };
    case 'boolean':
      return { name, type, on: '', off: '' };
  }
}

/** How a filter writes a control, for a hint beside it. */
export function usage(c: Control): string {
  switch (c.type) {
    case 'daterange':
      return `$${c.name}.start and $${c.name}.end`;
    case 'numrange':
      return `$${c.name}.min and $${c.name}.max`;
    case 'select':
      return `${c.source === 'tags' ? '+' : `${c.source}:`}$${c.name} or $${c.name}.asNative`;
    default:
      return `$${c.name}`;
  }
}

/**
 * The values a selection offers: those open tasks have in its source (or, with `completed`, completed tasks' too), by
 * `_unique`, a project's parents before it. A UDA with values offers those of them in use, in their order. What is picked is always offered.
 */
export async function choicesOf(
  c: Control & { type: 'select' },
  defined: string[] | undefined,
  run: Run = runCli,
): Promise<string[]> {
  const which = c.completed ? ['status.not:deleted'] : ['status.not:deleted', 'status.not:completed'];
  const result = (await run({ args: [...which, '_unique', c.source] })).result;
  let used = result.kind === 'text' ? result.lines.map((l) => l.trim()).filter(Boolean) : [];
  // A project's parents are offered before it: `project:FUL` picks `FUL.Chores` too.
  if (c.source === 'project')
    used = [...new Set(used.flatMap((p) => p.split('.').map((_, i, a) => a.slice(0, i + 1).join('.'))))];
  const offered = defined?.length ? defined.filter((v) => v && used.includes(v)) : used;
  return [...offered, ...(c.values ?? []).filter((v) => !offered.includes(v))];
}

export interface Zone {
  tz: number;
  week_starts_monday: boolean;
  now: number;
}

/** What the engine needs to cut dates into periods: the zone now in force, the first day of the week, and today. */
export function zoneNow(settings: Record<string, string> | undefined, now = Math.floor(Date.now() / 1000)): Zone {
  return {
    tz: tzOffsetSeconds(),
    // As the engine reads `weekstart`: Monday only if it says so.
    week_starts_monday: (settings?.weekstart ?? '').trim().toLowerCase() === 'monday',
    now,
  };
}

/** The numbers for a section from an `export` text. */
export function aggregate(text: string, section: Section, zone: Zone): Answer {
  const query: { measure: Measure; by?: By } = { measure: section.measure };
  if (section.by) query.by = section.by;
  return callHelper<Answer>('board_aggregate', text, query, zone);
}

/** Whether a type of section is drawn as a chart (not a figure or a table). */
export const isChartType = (t: SectionType): boolean => t !== 'number' && t !== 'table';

/** A pie, a donut or a polar chart has one series: its slices are the values. */
export const isRoundType = (t: SectionType): boolean => t === 'pie' || t === 'donut' || t === 'polar';

/** A bar, line or area chart can be stacked by a field. */
export const isStackableType = (t: SectionType): boolean => t === 'bar' || t === 'line' || t === 'area';

/** Whether a section's series are piled on each other: as `stacked` says, and by default when it is stacked by a field. */
export const isStacked = (section: Section): boolean => section.stacked ?? !!section.stackBy;

/** The key of a value a chart stacked by a field drew as a series (`(none)` is the empty value), for its colour. */
export const stackKey = (label: string): string => (label === '(none)' ? '' : label);

/** The series of a chart section: its own, or the one the section itself measures. */
export function seriesOf(section: Section): Series[] {
  return section.series?.length ? section.series : [{ label: section.title, measure: section.measure }];
}

/** Whether a chart by the value of an attribute shows a group: one of its `only` (when it has some) and none of its `except`. */
export function groupShown(section: Section, label: { key: string; label: string }): boolean {
  if (section.by?.time) return true;
  const is = (v: string) => v === label.key || v === label.label;
  return (!section.only?.length || section.only.some(is)) && !section.except?.some(is);
}

/**
 * The chart with its labels in the order the section asks for (the largest total first for a value, time order for a
 * date), only the groups it shows, and as many as it keeps (for a date in time order, the latest). A label's total is what its series add up to, so a stacked bar is as tall as it is sorted.
 */
export function orderChart(
  chart: Chart,
  section: Section,
  limit: number | null = typeof section.limit === 'number' ? section.limit : null,
): Chart {
  // Values come largest first; dates in time order, and groups the board writes in theirs.
  const sort = section.sort ?? (section.by?.field ? 'value-' : null);
  const total = (i: number) => chart.datasets.reduce((sum, d) => sum + (d.data[i] ?? 0), 0);
  const nothing = (i: number) => chart.datasets.every((d) => d.data[i] === null);
  let order = chart.labels.map((_, i) => i).filter((i) => groupShown(section, chart.labels[i]));
  if (sort) {
    const sign = sort.endsWith('-') ? -1 : 1;
    if (sort.startsWith('key')) order.sort((a, b) => sign * chart.labels[a].key.localeCompare(chart.labels[b].key));
    // A label with nothing to measure goes last, whichever way it is sorted.
    else
      order.sort((a, b) =>
        nothing(a) || nothing(b) ? Number(nothing(a)) - Number(nothing(b)) : sign * (total(a) - total(b)),
      );
  }
  if (limit && limit > 0) {
    // A date in time order keeps the latest periods (a week is `per day`, keep 7); any other order keeps its first.
    order = section.by?.time && !sort ? order.slice(-limit) : order.slice(0, limit);
  }
  return {
    unit: chart.unit,
    labels: order.map((i) => chart.labels[i]),
    datasets: chart.datasets.map((d) => ({
      ...d,
      data: order.map((i) => d.data[i]),
      counts: order.map((i) => d.counts[i]),
    })),
  };
}

/**
 * The grids of a heatmap with their columns in the order the section asks for and as many as it keeps, the same columns in each
 * (they are ordered together, by what all the rows add up to, so the grids line up).
 */
export function orderGrids(
  grids: Chart[],
  section: Section,
  limit: number | null = typeof section.limit === 'number' ? section.limit : null,
): Chart[] {
  const first = grids[0];
  if (!first) return grids;
  const together: Chart = { unit: first.unit, labels: first.labels, datasets: grids.flatMap((g) => g.datasets) };
  const keys = orderChart(together, section, limit).labels.map((l) => l.key);
  const at = new Map(first.labels.map((l, i) => [l.key, i]));
  const order = keys.map((k) => at.get(k) ?? 0);
  return grids.map((g) => ({
    ...g,
    labels: order.map((i) => g.labels[i]),
    datasets: g.datasets.map((d) => ({
      ...d,
      data: order.map((i) => d.data[i]),
      counts: order.map((i) => d.counts[i]),
    })),
  }));
}

/** A heatmap's rows in words: "weekday of end", "the value of project"; null when there are none. */
export function describeRows(rows: Rows | undefined): string | null {
  const part = { weekday: 'weekday', hour: 'hour', monthday: 'day of the month', month: 'month' };
  if (rows?.time) return `${part[rows.time.part] ?? rows.time.part} of ${rows.time.field}`;
  return rows?.field ? `the value of ${rows.field}` : null;
}

/** What one filter got: the filter it ran, and the tasks it picked, as the text `export` printed them. */
export interface Source {
  /** The series (or, for a number, the section) it is for. */
  label: string;
  filter: string;
  text: string;
}

/** What a section got: its result, and (for the info panel) where the result came from. */
export type SectionData =
  | { kind: 'answer'; answer: Answer; sources: Source[] }
  | { kind: 'chart'; chart: Chart; grids?: Chart[]; sources: Source[]; limit: number | null }
  | { kind: 'table'; result: CliResult; filter: string }
  | { kind: 'error'; message: string };

type Run = (input: { args: string[] }) => Promise<CliResponse>;

/**
 * Every section's data. Sections that run the same filter share one `export`; a table runs its report, as the Tasks
 * page does, with the section's filter.
 */
export async function loadBoard(
  board: Board,
  zone: Zone,
  run: Run = runCli,
  /**
   * The context's read filter for a filter's `export`, in parentheses (`contextWords`): `export` leaves the context
   * out, as Taskwarrior's does, and a board follows it unless its filter says `rc.context=`. A table runs its report,
   * which applies the context itself.
   */
  contextOf: (filter: string[]) => string[] = () => [],
  /** What a table without a report of its own runs: the one `default.command` names (`reportList.ts`). */
  defaultReport: string = TASKWARRIOR_DEFAULT_COMMAND,
): Promise<Record<string, SectionData>> {
  const exports = new Map<string, Promise<CliResult>>();
  /** The filter a section (or one of its series) runs, with the board's controls in it. */
  const controls = board.controls ?? [];
  const filterOf = (s: Section, x?: Series, g?: WrittenGroup) =>
    substituteControls(effectiveFilter(board, s, x, g), controls, zone);
  const exportOf = (filter: string) => {
    let p = exports.get(filter);
    if (!p) {
      const words = splitWords(filter);
      p = run({ args: [...contextOf(words), ...words, 'export'] }).then((r) => r.result);
      exports.set(filter, p);
    }
    return p;
  };
  /** The tasks a filter picks, as the text `export` prints; or why they could not be had. */
  const tasksOf = async (filter: string): Promise<{ text: string } | { error: string }> => {
    const result = await exportOf(filter);
    if (result.kind === 'error') return { error: result.message };
    if (result.kind !== 'file') return { error: 'The tasks could not be read.' };
    return { text: result.text };
  };
  const one = async (section: Section): Promise<[string, SectionData]> => {
    try {
      // A step written as a range's largest group is the step it is now.
      const s = { ...section, by: resolveBy(section.by, controls, zone) };
      if (s.type === 'table') {
        const filter = filterOf(s);
        const result = (await run({ args: [...splitWords(filter), s.report || defaultReport] })).result;
        return [
          s.id,
          result.kind === 'error' ? { kind: 'error', message: result.message } : { kind: 'table', result, filter },
        ];
      }
      if (s.type === 'number') {
        const filter = filterOf(s);
        const got = await tasksOf(filter);
        if ('error' in got) return [s.id, { kind: 'error', message: got.error }];
        const sources = [{ label: s.title, filter, text: got.text }];
        return [s.id, { kind: 'answer', answer: aggregate(got.text, s, zone), sources }];
      }
      // A chart: each series runs its own filter (those that share one share its export), and they are laid on one axis.
      // With groups the board writes, each series runs one for each group, and its tasks are those of each.
      const inputs: { label: string; tasks: string; measure: Measure; span?: Span; parts?: string[] }[] = [];
      const sources: Source[] = [];
      const groups = s.by?.groups ?? [];
      const many = seriesOf(s).length > 1;
      for (const x of seriesOf(s)) {
        if (groups.length) {
          const parts: string[] = [];
          for (const g of groups) {
            const filter = filterOf(s, x, g);
            const got = await tasksOf(filter);
            const label = many ? `${x.label} / ${g.label}` : g.label;
            if ('error' in got) return [s.id, { kind: 'error', message: `${label}: ${got.error}` }];
            parts.push(got.text);
            sources.push({ label, filter, text: got.text });
          }
          inputs.push({ label: x.label, tasks: '', measure: x.measure ?? s.measure, span: x.span, parts });
          continue;
        }
        const filter = filterOf(s, x);
        const got = await tasksOf(filter);
        if ('error' in got) return [s.id, { kind: 'error', message: `${x.label}: ${got.error}` }];
        inputs.push({ label: x.label, tasks: got.text, measure: x.measure ?? s.measure, span: x.span });
        sources.push({ label: x.label, filter, text: got.text });
      }
      const limit = keepOf(s.limit, controls, zone);
      if (s.type === 'heatmap' && s.by) {
        // A heatmap: a grid for each series (one, when they are stacked), the columns the same in each. With no rows a series is
        // a row, and stacked they are one row.
        const rows = s.rows ?? null;
        const grids = callHelper<Chart[]>('board_heatmap', inputs, s.by, rows, !!s.stacked, zone, controls);
        return [s.id, { kind: 'chart', chart: grids[0], grids, sources, limit }];
      }
      return [
        s.id,
        {
          kind: 'chart',
          // Stacked by a field, the engine makes a series of each value.
          chart: callHelper<Chart>('board_chart', inputs, s.by ?? null, zone, controls, s.stackBy ?? null),
          sources,
          limit,
        },
      ];
    } catch (e) {
      return [section.id, { kind: 'error', message: e instanceof Error ? e.message : String(e) }];
    }
  };
  return Object.fromEntries(await Promise.all(board.sections.map(one)));
}

/** A value for a screen: a duration the way Taskwarrior writes one, a number without trailing noise. */
export function formatValue(
  value: number | null,
  unit: Answer['unit'],
  compactDuration: (s: number) => string,
): string {
  if (value === null) return '–';
  if (unit === 'duration') return compactDuration(value);
  return Number.isInteger(value) ? String(value) : String(Math.round(value * 100) / 100);
}

/** A line saying what a chart shows, for a screen reader. */
export function describeChart(title: string, chart: Chart, fmt: (v: number | null) => string): string {
  if (!chart.labels.length) return `${title}: nothing to show.`;
  const shown = chart.labels.slice(0, 5).map((l, i) => {
    const values = chart.datasets.map((d) =>
      chart.datasets.length > 1 ? `${d.label} ${fmt(d.data[i])}` : fmt(d.data[i]),
    );
    return `${l.label} ${values.join(', ')}`;
  });
  const series =
    chart.datasets.length > 1
      ? `, ${chart.datasets.length} series (${chart.datasets.map((d) => d.label).join(', ')})`
      : '';
  return `${title}: ${chart.labels.length} ${chart.labels.length === 1 ? 'place' : 'places'}${series}. ${shown.join('; ')}${chart.labels.length > 5 ? '; …' : ''}.`;
}

/** A task as `export` prints it. */
export type ExportedTask = Record<string, unknown>;

/** The tasks in an `export` text: a JSON array (`json.array` on), or one task per line. */
export function parseTasks(text: string): ExportedTask[] {
  const t = text.trim();
  if (!t) return [];
  try {
    const v: unknown = JSON.parse(t);
    return Array.isArray(v) ? (v as ExportedTask[]) : [v as ExportedTask];
  } catch {
    return t
      .split('\n')
      .map((l) => l.trim())
      .filter(Boolean)
      .flatMap((l) => {
        try {
          return [JSON.parse(l) as ExportedTask];
        } catch {
          return [];
        }
      });
  }
}

/** A date as `export` prints it (`20261007T123000Z`) in seconds since 1970, or null for anything else. */
export function stampEpoch(v: unknown): number | null {
  const m = typeof v === 'string' ? /^(\d{4})(\d\d)(\d\d)T(\d\d)(\d\d)(\d\d)Z$/.exec(v) : null;
  return m ? Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]) / 1000 : null;
}

const FN_WORDS: Record<Fn, string> = { count: 'Count', sum: 'Sum', avg: 'Average', min: 'Smallest', max: 'Largest' };

/** What a measure computes, in words: "Count of tasks", "Sum of points". */
export function describeMeasure(m: Measure): string {
  return m.fn === 'count' ? 'Count of tasks' : `${FN_WORDS[m.fn]} of ${m.field || '…'}`;
}

/** What a chart is grouped by, in words: "project", "end, per week"; null when it is not grouped. */
export function describeBy(by: By | undefined): string | null {
  if (by?.time) {
    const r = by.time.range;
    const over =
      r === undefined ? '' : typeof r === 'string' ? `, over ${rangeLabel(r)}` : `, over ${r.start} to ${r.end}`;
    return `${by.time.field}, per ${by.time.step}${over}`;
  }
  return by?.field || null;
}
