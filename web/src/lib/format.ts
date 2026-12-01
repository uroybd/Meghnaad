// Report cells: what a column spec like `due.relative` or `description.truncated` shows for a task is the engine's
// (`tc_core::cells`); what is here is the zone the browser is in, and the styling hints a row has.

import { callHelper } from '../engine/helpers';
import type { Transformation } from './appsettings';
import type { DateFmt } from './dateformat';
import type { Markers } from './journal';
import type { MdNode } from './markdown';
import type { Column, ConfigResponse, Resolved, Row, UdaDef } from './types';
import { isOpen } from './iterative';

export interface Cell {
  text: string;
  /** The notes under the text (annotations): when each was made, its text, the moment that names it, and its Markdown. */
  notes?: { at: string; text: string; entry: number; blocks?: MdNode[] }[];
  /** The text as Markdown: a string UDA that uses any, or a description a transformation changed. */
  blocks?: MdNode[];
  cls?: string;
  /** A project path as coloured parts, so the dots between them can be muted. */
  segments?: { text: string }[];
  /** Tags, each shown as a pill. */
  chips?: string[];
  /** The task's uuid, for the copy tooltip on an ID cell. */
  uuid?: string;
  /** Other tasks this cell names (their uuids), each drawn as a link to its card. */
  links?: string[];
  /** A UDA with choices: where its value is among them (its pill's colour); -1 for one not among them (a grey pill). */
  choice?: number;
  /** A choice's words as the user's transformations have them, when a rule changed them: what its pill says. */
  label?: string;
  /** The value stored, where it is not what `text` shows (a date's seconds, a choice's value under its words). */
  value?: string;
  /** The cell shows nothing. */
  empty?: boolean;
  /** How it is styled (spec 0042): the taskrc's `style` where there is one, else this app's default for its roles. */
  look?: { roles: string[]; style?: Resolved };
}

export type UrgencyLevel = 'low' | 'mid' | 'high' | 'crit';

/**
 * How pressing a score is. Taskwarrior's `next` tag alone is worth 15 and a high priority 6, so
 * 15 and over means something is really on fire, and under 5 is background.
 */
export function urgencyLevel(u: number): UrgencyLevel {
  return u >= 15 ? 'crit' : u >= 10 ? 'high' : u >= 5 ? 'mid' : 'low';
}

export interface Ctx {
  /** Epoch seconds "now". */
  now: number;
  /** Viewer's UTC offset in seconds; omit to use the browser's. */
  tz?: number;
  udas?: Record<string, UdaDef>;
  /** Taskwarrior `dateformat*` patterns for table cells and for the notes under a description. */
  dates?: { report?: DateFmt; annotation?: DateFmt };
  /** `recurrence.indicator` (default R): what the `recur.indicator` column shows. */
  recurIndicator?: string;
  /** `active.indicator` (*), `tag.indicator` (+) and `dependency.indicator` (D). */
  indicators?: { active?: string; tag?: string; dependency?: string };
  /** `journal.time` marker texts: those annotations are bookkeeping and are left out of lists. */
  journal?: Markers | null;
  /** The user's field transformations (`appearance.transformations`), run before a text is drawn as Markdown. */
  transformations?: Transformation[];
  /** `appearance.idFallback`: a task with no ID shows its short uuid, dimmed, rather than `-`. */
  idFallback?: boolean;
  /** The taskrc's colours in force (the config's `colors`): what a cell's `look.style` is taken from. */
  colors?: Record<string, Resolved>;
  /**
   * The taskrc as the engine parsed it (the config's `config`). Given, the engine makes the rest of the context from it
   * and `report` (`tc_core::cells::Ctx::of`): its dates, indicators, journal and colours, as every front end's are, and
   * `dates`, `recurIndicator`, `indicators`, `journal` and `colors` here are not read.
   */
  config?: ConfigResponse['config'];
  /** The report shown, whose own `dateformat` comes first. */
  report?: string;
}

/** A cell's look, as the engine gives it. */
export type CellLook = NonNullable<Cell['look']>;

/**
 * Whether the engine made a cell a pill (one of a UDA's choices), and where its value is among the choices: a number,
 * null for a value not among them (a grey pill), undefined for a cell that is no pill.
 */
export function pillPlace(look: CellLook | undefined): number | null | undefined {
  for (const r of [...(look?.roles ?? [])].reverse()) {
    if (!r.startsWith('choice.')) continue;
    const n = r.slice('choice.'.length);
    return n === 'other' ? null : Number(n);
  }
  return undefined;
}

/**
 * How the web app draws each role a cell's look can carry (`tc_core::cells::ROLES`, the engine's `cell_roles`; spec
 * 0042): the taskrc's colour for it where the look carries one, else this app's own look. A test fails when the engine
 * gives a role that is not here.
 */
export const CELL_ROLES: Record<string, string> = {
  'uda.<name>': 'the taskrc’s colour for the field, on the cell (`look.style`)',
  'uda.<name>.<value>': 'the taskrc’s colour for the value; a priority’s `pri-*` class; a pill’s own hue',
  'choice.<n>': 'a pill, in the colour of its place among the values (`pillColor`)',
  'choice.other': 'a grey pill',
  urgency: 'nothing more than its band',
  'urgency.low': 'the `urg-low` class',
  'urgency.mid': 'the `urg-mid` class',
  'urgency.high': 'the `urg-high` class',
  'urgency.crit': 'the `urg-crit` class',
  dim: 'the `dim` class',
  multiline: 'the `multiline` class: its lines kept',
};

/**
 * The CSS classes a cell's roles are drawn with (spec 0042): this app's own look for them, where the taskrc gives no
 * colour. `uda.priority.H` is `pri-h`, `urgency.crit` is `urg-crit`, `dim` and `multiline` are themselves.
 */
export function roleClasses(look: CellLook | undefined): string {
  const out: string[] = [];
  for (const r of look?.roles ?? []) {
    if (r === 'dim' || r === 'multiline') out.push(r);
    else if (r.startsWith('uda.priority.')) out.push(`pri-${r.slice('uda.priority.'.length).toLowerCase()}`);
    else if (r.startsWith('urgency.')) out.push(`urg-${r.slice('urgency.'.length)}`);
  }
  return out.join(' ');
}

export function shortUuid(u: string): string {
  return u.slice(0, 8);
}

/** A project path as its parts (`Home.Kitchen` is `Home` and `Kitchen`). */
export function projectSegments(path: string): { text: string }[] {
  return path.split('.').map((s) => ({ text: s }));
}

const DATE_PROPS = ['entry', 'start', 'end', 'due', 'wait', 'scheduled', 'until', 'modified'] as const;
const FORTNIGHT = 14 * 86400;

/** The browser's offset east of UTC at a moment (it changes with summer time). */
const browserOffset = (ts: number) => -new Date(ts * 1000).getTimezoneOffset() * 60;

/**
 * The offsets the browser's zone had over the moments in the rows, as `[from, offset]` pairs: the engine writes the dates
 * but cannot ask the browser which offset applied, so it is told. Samples a fortnight apart, and finds the exact moment of
 * a change by halving.
 */
function offsetsFor(rows: Row[], now: number): [number, number][] {
  let lo = now;
  let hi = now;
  const see = (t: number | null | undefined) => {
    if (t == null) return;
    lo = Math.min(lo, t);
    hi = Math.max(hi, t);
  };
  for (const r of rows) {
    for (const p of DATE_PROPS) see(r[p]);
    for (const a of r.annotations) see(a.entry);
  }
  const out: [number, number][] = [[lo, browserOffset(lo)]];
  for (let t = lo; t < hi;) {
    const next = Math.min(t + FORTNIGHT, hi);
    const here = out[out.length - 1][1];
    if (browserOffset(next) !== here) {
      let a = t;
      let b = next;
      while (b - a > 1) {
        const mid = Math.floor((a + b) / 2);
        if (browserOffset(mid) === here) a = mid;
        else b = mid;
      }
      out.push([b, browserOffset(b)]);
    }
    t = next;
  }
  return out;
}

/** The cells of a table, and which of its columns have nothing in them. */
export interface Table {
  /** `cells[row][column]` */
  cells: Cell[][];
  /** Per column: nothing in it for any row. Without `print.empty.columns` a table leaves such a column out. */
  empty: boolean[];
}

/** What the engine is sent for a table's cells: its columns, and the context, as `tc_core::cells::Ctx` reads it. */
function wireOf(columns: Column[], rows: Row[], ctx: Ctx) {
  const cols = columns.map(({ name, format, kind }) => ({ name, format, kind }));
  const clock = {
    now: ctx.now,
    tz: ctx.tz ?? browserOffset(ctx.now),
    offsets: ctx.tz == null ? offsetsFor(rows, ctx.now) : [],
  };
  // The engine's view: the taskrc, the report, the appearance and the clock; it makes the context itself.
  if (ctx.config) {
    const wire = {
      ...clock,
      config: ctx.config,
      report: ctx.report ?? null,
      transformations: ctx.transformations ?? [],
      id_fallback: ctx.idFallback ?? false,
    };
    return { cols, wire };
  }
  const udas = Object.fromEntries(
    Object.entries(ctx.udas ?? {}).map(([k, u]) => [
      k,
      { type: u.type, indicator: u.indicator, values: u.values ?? [] },
    ]),
  );
  const wire = {
    ...clock,
    udas,
    dates: ctx.dates,
    recur_indicator: ctx.recurIndicator,
    indicators: ctx.indicators,
    journal: ctx.journal,
    transformations: ctx.transformations,
    id_fallback: ctx.idFallback ?? false,
    colors: ctx.colors ?? {},
  };
  return { cols, wire };
}

/**
 * What every cell shows, and which columns are empty: the engine works them out (`tc_core::cells`), all in one
 * call. Without a `tz` the browser's zone applies, at each moment's own offset.
 */
export function formatTable(columns: Column[], rows: Row[], ctx: Ctx): Table {
  if (!rows.length || !columns.length) return { cells: rows.map(() => []), empty: columns.map(() => true) };
  const { cols, wire } = wireOf(columns, rows, ctx);
  type Wire = Omit<Cell, 'segments'> & { segments?: string[] };
  const table = callHelper<{ cells: Wire[][]; empty: boolean[] }>('format_cells', cols, rows, wire);
  return {
    empty: table.empty,
    cells: table.cells.map((r) =>
      r.map((c) => (c.segments ? { ...c, segments: c.segments.map((text) => ({ text })) } : (c as Cell))),
    ),
  };
}

/**
 * Which columns show nothing in any row (for `print.empty.columns`), without making every row's cells: what a table
 * whose rows are made a few at a time ([formatRows]) leaves out.
 */
export function emptyColumns(columns: Column[], rows: Row[], ctx: Ctx): boolean[] {
  if (!rows.length || !columns.length) return columns.map(() => true);
  const { cols, wire } = wireOf(columns, rows, ctx);
  return callHelper<boolean[]>('empty_columns', cols, rows, wire);
}

/** The rows a table has made, per table (its `ctx`), kept while its columns and settings stay the same. */
const made = new WeakMap<Ctx, { columns: Column[]; cells: WeakMap<Row, Cell[]> }>();

/**
 * The cells of just the rows drawn (`rows`, a long report's first few hundred): each row is made once and kept, so
 * drawing more makes only the new ones. A new `ctx` or new columns start again.
 */
export function formatRows(columns: Column[], rows: Row[], ctx: Ctx): Cell[][] {
  let kept = made.get(ctx);
  if (!kept || kept.columns !== columns) {
    kept = { columns, cells: new WeakMap() };
    made.set(ctx, kept);
  }
  const cells = kept.cells;
  const missing = rows.filter((r) => !cells.has(r));
  if (missing.length) {
    const fresh = formatTable(columns, missing, ctx).cells;
    missing.forEach((r, i) => cells.set(r, fresh[i]));
  }
  return rows.map((r) => cells.get(r) ?? []);
}

/** Just the cells of a table (see [formatTable]). */
export function formatCells(columns: Column[], rows: Row[], ctx: Ctx): Cell[][] {
  return formatTable(columns, rows, ctx).cells;
}

/** CSS classes for a whole row. */
export function rowClass(row: Row): string {
  const c: string[] = [];
  if (row.status === 'completed' || row.status === 'deleted') c.push('done', row.status);
  if (row.waiting) c.push('waiting');
  if (row.blocked) c.push('blocked');
  if (row.start != null && isOpen(row.status)) c.push('active');
  return c.join(' ');
}

/** A UDA's display label, falling back to its name. */
export function udaLabel(def: UdaDef): string {
  return def.label || def.name;
}

/**
 * A number as it is drawn: without the zeros a decimal ends in. `task import` stores a JSON number as Taskwarrior writes a
 * double (`0` as `0.000000`, `2.5` as `2.500000`), and a screen shows `0` and `2.5`; anything but a plain decimal is left as
 * it is. Only the drawing: the task and its exports keep what is stored.
 */
export function trimNumber(text: string): string {
  return /^\s*-?\d+\.\d+\s*$/.test(text) ? text.trim().replace(/0+$/, '').replace(/\.$/, '') : text;
}
