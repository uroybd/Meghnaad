// Reports whose names start with `_` are Taskwarrior's hidden helpers (`_reviewed`, `_unique`): they are for scripts and
// other commands, so lists a person picks from leave them out until asked, as `task reports` does. Typing one still works.

import { splitWords } from './cmdline';
import type { ReportMeta } from './types';

export const isHiddenReport = (name: string): boolean => name.startsWith('_');

/**
 * The reports to offer: all of them when `showAll`, otherwise those not hidden, plus the one in use (a hidden report
 * that was opened by name must not vanish from under the person looking at it).
 */
export function offeredReports(reports: ReportMeta[], showAll: boolean, current: string): ReportMeta[] {
  return showAll ? reports : reports.filter((r) => !isHiddenReport(r.name) || r.name === current);
}

/** What `task` runs with no command when the taskrc doesn't say (`default.command`'s default). */
export const TASKWARRIOR_DEFAULT_COMMAND = 'next';

/**
 * The report a page opens when nothing else names one: the first report `default.command` names (`list project:Home`
 * is `list`), as a bare `task` runs it. Where it names none (a command such as `summary`), `next` when there is one, else
 * the first report.
 */
/**
 * The report a calendar day opens its tasks in: `calendar.details.report`, the one `task calendar` prints the months'
 * tasks with under `calendar.details=full` (`list` unless the taskrc says), else the default report when that is gone.
 */
export function calendarReport(settings: Record<string, string> | undefined, reports: ReportMeta[]): string {
  const named = settings?.['calendar.details.report']?.trim() || TASKWARRIOR_CALENDAR_REPORT;
  return reports.some((r) => r.name === named) ? named : defaultReport(settings, reports);
}

/** `calendar.details.report`'s default in Taskwarrior. */
export const TASKWARRIOR_CALENDAR_REPORT = 'list';

export function defaultReport(settings: Record<string, string> | undefined, reports: ReportMeta[]): string {
  const line = settings?.['default.command']?.trim() || TASKWARRIOR_DEFAULT_COMMAND;
  const named = splitWords(line).find((w) => reports.some((r) => r.name === w));
  if (named) return named;
  if (!reports.length || reports.some((r) => r.name === TASKWARRIOR_DEFAULT_COMMAND))
    return TASKWARRIOR_DEFAULT_COMMAND;
  return reports[0].name;
}
