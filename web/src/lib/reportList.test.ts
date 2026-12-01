import { describe, expect, it } from 'vitest';
import { calendarReport, defaultReport, isHiddenReport, offeredReports } from './reportList';
import type { ReportMeta } from './types';

const r = (name: string): ReportMeta => ({ name, description: null, columns: [], filter: null, sort: null });
const ALL = [r('next'), r('_reviewed'), r('list'), r('_unique'), r('my_report')];
const names = (l: ReportMeta[]) => l.map((x) => x.name);

describe('hidden reports', () => {
  it('are the ones whose names start with an underscore', () => {
    expect(isHiddenReport('_reviewed')).toBe(true);
    for (const n of ['next', 'my_report', 'a_', '']) expect(isHiddenReport(n), n).toBe(false);
  });

  it('are left out of what is offered, unless all are asked for', () => {
    expect(names(offeredReports(ALL, false, 'next'))).toEqual(['next', 'list', 'my_report']);
    expect(names(offeredReports(ALL, true, 'next'))).toEqual(['next', '_reviewed', 'list', '_unique', 'my_report']);
  });

  it('stay offered while one of them is the report in use', () => {
    expect(names(offeredReports(ALL, false, '_reviewed'))).toEqual(['next', '_reviewed', 'list', 'my_report']);
  });

  it('leave the list as it is when there are none', () => {
    const plain = [r('next'), r('list')];
    expect(offeredReports(plain, false, 'next')).toEqual(plain);
  });
});

describe('the default report', () => {
  it('is the report default.command names, as a bare task runs it', () => {
    expect(defaultReport({ 'default.command': 'list' }, ALL)).toBe('list');
    expect(defaultReport({ 'default.command': 'project:Home my_report' }, ALL)).toBe('my_report');
    expect(defaultReport({ 'default.command': 'list project:Home' }, ALL)).toBe('list');
  });

  it("is Taskwarrior's next when the taskrc doesn't say, or names no report", () => {
    expect(defaultReport({}, ALL)).toBe('next');
    expect(defaultReport(undefined, [])).toBe('next');
    expect(defaultReport({ 'default.command': 'summary' }, ALL)).toBe('next');
    expect(defaultReport({ 'default.command': 'summary' }, [r('list'), r('ls')])).toBe('list');
  });
});

describe("a calendar day's report", () => {
  it('is calendar.details.report, list unless the taskrc says', () => {
    expect(calendarReport({}, ALL)).toBe('list');
    expect(calendarReport({ 'calendar.details.report': 'my_report' }, ALL)).toBe('my_report');
  });

  it('is the default report when that one is gone', () => {
    expect(calendarReport({ 'calendar.details.report': 'gone', 'default.command': 'my_report' }, ALL)).toBe(
      'my_report',
    );
    expect(calendarReport({}, [r('next')])).toBe('next');
  });
});
