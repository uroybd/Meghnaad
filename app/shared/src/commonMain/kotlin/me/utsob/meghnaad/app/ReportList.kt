package me.utsob.meghnaad.app

// Reports whose names start with `_` are Taskwarrior's hidden helpers (`_reviewed`, `_unique`): they are for scripts and other
// commands, so the lists a person picks from leave them out until asked, as `task reports` does. Typing one still works
// (web/src/lib/reportList.ts).

fun isHiddenReport(name: String): Boolean = name.startsWith("_")

/**
 * The reports to offer: all of them when [showAll], otherwise those not hidden, plus the one in use (a hidden report that was
 * opened by name must not vanish from under the person looking at it).
 */
/** What `task` runs with no command when the taskrc doesn't say (`default.command`'s default). */
const val TASKWARRIOR_DEFAULT_COMMAND = "next"

/**
 * The report a page opens when nothing else names one: the first report `default.command` names (`list project:Home` is
 * `list`), as a bare `task` runs it. Where it names none (a command such as `summary`), `next` when there is one, else the
 * first report (reportList.ts).
 */
fun defaultReport(settings: Map<String, String>?, reports: List<ReportMeta>): String {
    val line = settings?.get("default.command")?.trim()?.ifEmpty { null } ?: TASKWARRIOR_DEFAULT_COMMAND
    splitWords(line).firstOrNull { w -> reports.any { it.name == w } }?.let { return it }
    if (reports.isEmpty() || reports.any { it.name == TASKWARRIOR_DEFAULT_COMMAND }) return TASKWARRIOR_DEFAULT_COMMAND
    return reports[0].name
}

fun offeredReports(reports: List<ReportMeta>, showAll: Boolean, current: String): List<ReportMeta> =
    if (showAll) reports else reports.filter { !isHiddenReport(it.name) || it.name == current }
