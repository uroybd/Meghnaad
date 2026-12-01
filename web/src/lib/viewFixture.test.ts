// @vitest-environment jsdom
// Spec 0042's shared fixture (`crates/tc-core/tests/fixtures/view/`, described there) through the web app's table:
// `formatTable` must make the cells the engine's test checked in, every role among them is one the app draws, and
// `ReportTable` draws them. The table's drawing works out no colour, pill hue or date format of its own.
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import ReportTable from './ReportTable.svelte';
import { parseSettings } from './appsettings';
import { callHelper } from '../engine/helpers';
import { CELL_ROLES, formatTable, roleClasses, type Cell } from './format';
import { store } from './store.svelte';
import type { Column, ConfigResponse, ReportResult, Row } from './types';

const read = (name: string) => readFileSync(`../crates/tc-core/tests/fixtures/view/${name}`, 'utf8');
const expected = JSON.parse(read('expected.json')) as {
  columns: Column[];
  /** The rows a cell reads, as the engine makes them from the export: no more than `tc_core::cells::Row` has. */
  rows: Omit<Row, 'virtual_tags' | 'orphans' | 'sessions' | 'active_seconds'>[];
  config: ConfigResponse['config'];
  table: { cells: Cell[][]; empty: boolean[] };
};
const view = JSON.parse(read('view.json')) as {
  report: string;
  now: number;
  tz: number;
  matches: Record<string, string[]>;
};
const settingsText = read('settings.json');
const settings = JSON.parse(settingsText) as {
  appearance: { idFallback: boolean; transformations: { condition?: string }[] };
};

/** Whether `role` is an instance of the pattern `pattern` (`uda.<name>.<value>` is `uda.size.L`). */
function instance(role: string, pattern: string): boolean {
  const r = role.split('.');
  const p = pattern.split('.');
  return (
    r.length === p.length &&
    r.every((w, i) => (p[i] === '<n>' ? /^\d+$/.test(w) : p[i].startsWith('<') ? w !== '' : w === p[i]))
  );
}

let app: ReturnType<typeof mount> | null = null;
afterEach(() => {
  if (app) unmount(app);
  app = null;
  document.body.innerHTML = '';
  store.config = null;
  store.appSettings = null;
  store.conditionTasks = {};
  vi.restoreAllMocks();
});

describe('the shared fixture (spec 0042)', () => {
  it('is made into the engine’s cells', () => {
    const transformations = settings.appearance.transformations.map((r) =>
      r.condition ? { ...r, tasks: view.matches[r.condition] } : r,
    );
    const table = formatTable(expected.columns, expected.rows as Row[], {
      now: view.now,
      tz: view.tz,
      config: expected.config,
      report: view.report,
      transformations: transformations as never,
      idFallback: settings.appearance.idFallback,
    });
    // The page holds a project's parts as objects to draw; the engine gives their words.
    const cells = table.cells.map((r) =>
      r.map((c) => (c.segments ? { ...c, segments: c.segments.map((s) => s.text) } : c)),
    );
    expect({ ...table, cells }).toEqual(expected.table);
  });

  it('has every role drawn, and every role the engine gives', () => {
    expect(Object.keys(CELL_ROLES).sort()).toEqual([...callHelper<string[]>('cell_roles')].sort());
    for (const role of expected.table.cells.flat().flatMap((c) => c.look?.roles ?? [])) {
      expect(
        Object.keys(CELL_ROLES).some((p) => instance(role, p)),
        role,
      ).toBe(true);
    }
  });

  it('is drawn by the table as the engine made it', () => {
    // The fixture's zone, UTC, for the dates the page makes in the browser's.
    vi.spyOn(Date.prototype, 'getTimezoneOffset').mockReturnValue(0);
    store.now = view.now;
    store.config = { colors: {}, config: expected.config } as unknown as ConfigResponse;
    store.appSettings = parseSettings(settingsText);
    store.conditionTasks = view.matches;
    const rows = expected.rows.map((r) => ({
      virtual_tags: [],
      orphans: [],
      sessions: [],
      active_seconds: null,
      ...r,
    }));
    const result: ReportResult = {
      kind: 'report',
      report: view.report,
      description: null,
      columns: expected.columns,
      rows: rows as Row[],
      breaks: rows.map(() => false),
      matched: rows.length,
      sort: null,
    };
    app = mount(ReportTable, { target: document.body, props: { result } });
    flushSync();
    const shown = expected.columns.flatMap((_, j) => (expected.table.empty[j] ? [] : [j]));
    const trs = [...document.querySelectorAll('tbody tr')];
    expect(trs).toHaveLength(rows.length);
    trs.forEach((tr, i) => {
      const tds = [...tr.querySelectorAll('td')].filter((td) => !td.classList.contains('actions'));
      expect(tds).toHaveLength(shown.length);
      shown.forEach((j, k) => {
        const c = expected.table.cells[i][j];
        const td = tds[k];
        const words = c.chips ?? (c.label ?? c.text).split('\n').filter((l) => !c.blocks && l.trim());
        for (const line of words) {
          expect(td.textContent, `${expected.columns[j].spec} of row ${i}`).toContain(line.trim());
        }
        for (const cls of roleClasses(c.look).split(' ').filter(Boolean)) expect(td.classList).toContain(cls);
        const pill = td.querySelector('.choice');
        expect(pill != null, `${expected.columns[j].spec} of row ${i} is a pill`).toBe(
          (c.look?.roles ?? []).some((r) => r.startsWith('choice.')),
        );
        if (pill) expect(pill.classList.contains('other')).toBe(c.look!.roles.includes('choice.other'));
      });
    });
  });

  it('works out no colour, pill hue or date format in the table’s drawing', () => {
    for (const file of ['ReportTable.svelte', 'ReportRows.svelte', 'ReportCell.svelte']) {
      // The one left: a card's priority ribbon on a phone, which spec 0042's step 4 takes from the engine.
      const ribbon = /function ribbon\(row: Row\): string \{[^}]*\}/;
      const code = readFileSync(`src/lib/${file}`, 'utf8').replace(ribbon, '');
      for (const word of [
        'config?.colors',
        'config.colors',
        'valueColors',
        'choiceColor',
        'choiceOf',
        'formatFor',
        'dateformat',
      ]) {
        expect(code.includes(word), `${file} uses ${word}`).toBe(false);
      }
    }
  });
});
