import { describe, expect, it } from 'vitest';
import {
  emptyColumns,
  formatCells,
  formatRows,
  formatTable,
  pillPlace,
  projectSegments,
  roleClasses,
  rowClass,
  trimNumber,
  urgencyLevel,
  type Ctx,
} from './format';
import type { Column, Row } from './types';

const NOW = 1_791_376_200; // 2026-10-07T12:30:00Z
const DAY = 86400;

function row(over: Partial<Row> = {}): Row {
  return {
    uuid: 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee',
    status: 'pending',
    description: 'Buy milk',
    project: null,
    priority: null,
    tags: [],
    annotations: [],
    entry: NOW - 3 * DAY,
    modified: null,
    start: null,
    end: null,
    due: null,
    wait: null,
    scheduled: null,
    until: null,
    depends: [],
    blocked: false,
    blocking: false,
    recur: null,
    parent: null,
    mask: null,
    imask: null,
    extra: {},
    urgency: 4.5,
    id: 3,
    virtual_tags: [],
    orphans: [],
    active_seconds: null,
    sessions: [],
    ...over,
  };
}

function col(spec: string, kind: Column['kind'] = 'string'): Column {
  const [name, format] = spec.split('.');
  return { spec, name, format: format ?? null, label: name, kind };
}

const ctx: Ctx = { now: NOW, tz: 0 };

// What each format shows is the engine's (`tc_core::cells`, tested there); these check that the page hands it the table and
// gets the cells back as it draws them.
const cells = (cols: Column[], rows: Row[], c = ctx) => formatCells(cols, rows, c);
const cell = (c: Column, r: Row, x = ctx) => cells([c], [r], x)[0][0];

describe('formatCells', () => {
  it('answers a cell for every row and column, in order', () => {
    const out = cells([col('id'), col('description')], [row(), row({ id: null, description: 'Other' })]);
    expect(out.map((r) => r.map((c) => c.text))).toEqual([
      ['3', 'Buy milk'],
      ['-', 'Other'],
    ]);
    expect(cells([col('id')], [])).toEqual([]);
  });

  it('keeps what a cell carries besides its text', () => {
    expect(cell(col('id'), row({ id: null }))).toEqual({ text: '-', uuid: row().uuid });
    expect(cell(col('id'), row({ id: null }), { ...ctx, idFallback: true })).toEqual({
      text: 'aaaaaaaa',
      cls: 'dim',
      look: { roles: ['dim'] },
      uuid: row().uuid,
    });
    expect(cell(col('project'), row({ project: 'Home.Kitchen' })).segments).toEqual(projectSegments('Home.Kitchen'));
    expect(cell(col('tags'), row({ tags: ['a', 'b'] })).chips).toEqual(['a', 'b']);
    expect(cell(col('description'), row({ annotations: [{ entry: NOW, text: 'n' }] })).notes).toEqual([
      { at: '2026-10-07 12:30', text: 'n', entry: NOW },
    ]);
  });

  it('carries the Markdown of a note and of a string UDA, and only when there is any', () => {
    const udas = {
      plan: { name: 'plan', type: 'string' as const, label: null, values: [], default: null, indicator: null },
    };
    const r = row({
      annotations: [
        { entry: NOW, text: '- [ ] milk' },
        { entry: NOW + 1, text: 'plain words' },
      ],
      extra: { plan: 'do **this**' },
    });
    const notes = cell(col('description'), r).notes!;
    expect(notes[0].blocks?.[0].t).toBe('ul');
    expect(notes[1].blocks).toBeUndefined();
    const plan = cell(col('plan'), r, { ...ctx, udas });
    expect(plan.text).toBe('do **this**');
    expect(plan.blocks?.[0].c?.map((n) => n.t)).toEqual(['text', 'b']);
    expect(cell(col('plan'), row({ extra: { plan: 'words' } }), { ...ctx, udas }).blocks).toBeUndefined();
  });

  it('writes dates in the pattern and the zone it is given', () => {
    const due = NOW + 2 * DAY;
    expect(cell(col('due'), row({ due })).text).toBe('2026-10-09 12:30');
    const dates = { report: { pattern: 'D/M/Y H:N', weekstart: 1 as const } };
    expect(cell(col('due'), row({ due }), { ...ctx, tz: 3600, dates }).text).toBe('09/10/2026 13:30');
    expect(cell(col('due.relative'), row({ due })).text).toBe('2d');
  });

  it('takes the udas a cell needs', () => {
    const udas = {
      ship: { name: 'ship', type: 'date' as const, label: null, values: [], default: null, indicator: null },
    };
    expect(cell(col('ship', 'date'), row({ extra: { ship: String(NOW) } }), { ...ctx, udas }).text).toBe(
      '2026-10-07 12:30',
    );
  });

  it('uses the browser zone, at the offset each moment had, when none is given', () => {
    const jan = Date.UTC(2026, 0, 15, 12) / 1000;
    const jul = Date.UTC(2026, 6, 15, 12) / 1000;
    const local = (t: number) => {
      const d = new Date(t * 1000);
      const p = (n: number) => String(n).padStart(2, '0');
      return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
    };
    const out = cells([col('due')], [row({ due: jan }), row({ due: jul })], { now: NOW });
    expect(out.map((r) => r[0].text)).toEqual([local(jan), local(jul)].map((s) => s.replace(/ 00:00$/, '')));
  });
});

describe('rowClass', () => {
  it('flags state', () => {
    expect(rowClass(row({ status: 'completed' }))).toBe('done completed');
    expect(rowClass(row({ status: 'deleted' }))).toBe('done deleted');
    expect(rowClass(row({ start: NOW, blocked: true }))).toBe('blocked active');
    expect(rowClass(row())).toBe('');
  });
});

describe('urgencyLevel', () => {
  it('has thresholds at 5, 10 and 15', () => {
    expect([4.99, 5, 10, 15].map(urgencyLevel)).toEqual(['low', 'mid', 'high', 'crit']);
  });
});

describe('trimNumber', () => {
  it('drops the zeros a decimal ends in and leaves anything else', () => {
    expect(trimNumber('0.000000')).toBe('0');
    expect(trimNumber('2.500000')).toBe('2.5');
    expect(trimNumber(' -0.125000 ')).toBe('-0.125');
    expect(trimNumber('0.333333')).toBe('0.333333');
    for (const t of ['3', '100', '', '1e5', 'PT2H', 'v1.0']) expect(trimNumber(t)).toBe(t);
  });
});

describe('the engine’s look (spec 0042)', () => {
  it('maps a cell’s roles to this app’s classes, and finds a pill’s place', () => {
    expect(roleClasses({ roles: ['uda.priority', 'uda.priority.H'] })).toBe('pri-h');
    expect(roleClasses({ roles: ['urgency', 'urgency.crit'] })).toBe('urg-crit');
    expect(roleClasses({ roles: ['dim'] })).toBe('dim');
    expect(roleClasses(undefined)).toBe('');
    expect(pillPlace({ roles: ['uda.size', 'uda.size.M', 'choice.2'] })).toBe(2);
    expect(pillPlace({ roles: ['uda.size', 'uda.size.XL', 'choice.other'] })).toBeNull();
    expect(pillPlace({ roles: ['dim'] })).toBeUndefined();
  });

  it('gives a priority cell its roles and the taskrc’s colour for it', () => {
    const c = formatCells([col('priority')], [row({ priority: 'H' })], {
      ...ctx,
      colors: { 'uda.priority.H': { fg: 1, bold: true } },
    })[0][0];
    expect(c.look).toEqual({ roles: ['uda.priority', 'uda.priority.H'], style: { fg: 1, bold: true } });
  });
});

describe('a table made a few rows at a time', () => {
  const cols = [col('description'), col('project')];

  it('makes each row once, and the same cells as the whole table', () => {
    const rows = [row({ uuid: 'a', description: 'one' }), row({ uuid: 'b', description: 'two', project: 'Home' })];
    const mine: Ctx = { ...ctx };
    const first = formatRows(cols, rows.slice(0, 1), mine);
    const both = formatRows(cols, rows, mine);
    expect(both[0]).toBe(first[0]);
    expect(both).toEqual(formatTable(cols, rows, mine).cells);
  });

  it('says which columns are empty in every row without making them', () => {
    const rows = [row({ description: 'one' }), row({ description: 'two' })];
    expect(emptyColumns(cols, rows, ctx)).toEqual([false, true]);
    expect(emptyColumns(cols, rows, ctx)).toEqual(formatTable(cols, rows, ctx).empty);
  });
});

describe('the context the engine makes (spec 0042)', () => {
  const config = {
    settings: { dateformat: 'D.M.Y' },
    reports: { next: { dateformat: 'M/D/Y' } },
    udas: { size: { name: 'size', type: 'string', label: null, values: ['S', 'M'], default: null, indicator: null } },
    contexts: {},
    active_context: null,
    urgency: {},
  } as unknown as NonNullable<Ctx['config']>;
  const view: Ctx = { now: NOW, tz: 0, config, report: 'next' };

  it('takes the report’s own dateformat first, and the taskrc’s for another report', () => {
    const due = col('due', 'date');
    expect(cell(due, row({ due: NOW + DAY }), view).text).toBe('10/08/2026');
    expect(cell(due, row({ due: NOW + DAY }), { ...view, report: 'list' }).text).toBe('08.10.2026');
  });

  it('styles from the taskrc with Taskwarrior’s own defaults, and places a choice', () => {
    expect(cell(col('priority'), row({ priority: 'H' }), view).look?.style).toMatchObject({ fg: 255 });
    expect(pillPlace(cell(col('size'), row({ extra: { size: 'M' } }), view).look)).toBe(1);
  });
});
