package me.utsob.meghnaad.app

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// Report cells: what a column spec like `due.relative` or `description.truncated` shows for a task is the engine's
// (`tc_core::cells`, through the helpers); what is here is the zone the phone is in and the styling hints a row has.

/** A note under a description: when it was made, its text, and its Markdown when it uses any. */
@Serializable
data class NoteCell(val at: String, val text: String, val entry: Long, val blocks: List<Md>? = null)

/** What a cell shows. */
@Serializable
data class Cell(
    val text: String,
    /** The notes under the text (annotations). */
    val notes: List<NoteCell>? = null,
    /** The text as Markdown, in a string UDA that uses any. */
    val blocks: List<Md>? = null,
    /** How to style it: `dim`, `multiline`, `pri-h`, `urg-crit`, … */
    val cls: String? = null,
    /** A project path as its parts, so the dots between them can be muted. */
    val segments: List<String>? = null,
    /** Tags, each shown as a pill. */
    val chips: List<String>? = null,
    /** The task's uuid, for copying it from an id cell. */
    val uuid: String? = null,
    /** Other tasks this cell names (their uuids), each drawn as a link. */
    val links: List<String>? = null,
    /** A UDA with choices: where its value is among them (its pill's colour); -1 for one not among them (a grey pill). */
    val choice: Int? = null,
    /** A choice's words as the user's transformations have them, when a rule changed them: what its pill says. */
    val label: String? = null,
    /** The value stored, where it is not what [text] shows (a date's seconds, a choice's value under its words). */
    val value: String? = null,
    /** The cell shows nothing. */
    val empty: Boolean = false,
    /** How it is styled (spec 0042): the taskrc's [CellLook.style] where there is one, else this app's look for its roles. */
    val look: CellLook? = null,
)

/** How a cell is styled, as the engine gives it: what it is, most particular last, and the taskrc's own style for it. */
@Serializable
data class CellLook(val roles: List<String> = emptyList(), val style: Resolved? = null)

/**
 * Whether the engine made a cell a pill (one of a UDA's choices), and where its value is among the choices: its place,
 * -1 for a value not among them (a grey pill), null for a cell that is no pill (web/src/lib/format.ts, `pillPlace`).
 */
fun CellLook?.pillPlace(): Int? {
    for (r in this?.roles.orEmpty().asReversed()) {
        val n = r.removePrefix("choice.")
        if (n == r) continue
        return if (n == "other") -1 else n.toIntOrNull()
    }
    return null
}

/**
 * How the phone draws each role a cell's look can carry (`tc_core::cells::ROLES`, the engine's `cell_roles`; spec
 * 0042): the taskrc's colour for it where the look carries one, else this app's theme. A test fails when the engine
 * gives a role that is not here.
 */
val CELL_ROLES: Map<String, String> = mapOf(
    "uda.<name>" to "the field's value, in the row's tone",
    "uda.<name>.<value>" to "a priority's tone and its pill's wash (the taskrc's colour first); a pill's own hue",
    "choice.<n>" to "a pill, in the colour of its place among the values (pillColor)",
    "choice.other" to "a grey pill",
    "urgency" to "nothing more than its band",
    "urgency.low" to "the quiet tone",
    "urgency.mid" to "the base tone, medium weight",
    "urgency.high" to "the warning tone",
    "urgency.crit" to "the error tone, bold",
    "dim" to "the quiet tone",
    "multiline" to "more lines before it is cut",
)

/** Whether [role] is one of the look's roles. */
fun CellLook?.has(role: String): Boolean = this?.roles?.contains(role) == true

/** The last of the look's roles that starts with [prefix], without it (`uda.priority.` gives `H`). */
fun CellLook?.after(prefix: String): String? = this?.roles?.lastOrNull { it.startsWith(prefix) }?.removePrefix(prefix)

enum class UrgencyLevel { Low, Mid, High, Crit }

/**
 * How pressing a score is. Taskwarrior's `next` tag alone is worth 15 and a high priority 6, so 15 and over means something
 * is really on fire, and under 5 is background.
 */
fun urgencyLevel(u: Double): UrgencyLevel = when {
    u >= 15 -> UrgencyLevel.Crit
    u >= 10 -> UrgencyLevel.High
    u >= 5 -> UrgencyLevel.Mid
    else -> UrgencyLevel.Low
}

data class Indicators(val active: String? = null, val tag: String? = null, val dependency: String? = null)

/** What a cell needs to know besides the task. */
data class Ctx(
    /** Epoch seconds "now". */
    val now: Long,
    /** The viewer's offset east of UTC in seconds, for a time with no better offset. */
    val tz: Int = 0,
    /** The offset in force at a moment (it differs across a change of summer time); [tz] when not given. */
    val offsetAt: ((Long) -> Int)? = null,
    val udas: Map<String, UdaDef> = emptyMap(),
    /** Taskwarrior `dateformat*` patterns for table cells and for the notes under a description. */
    val reportDates: DateFmt? = null,
    val annotationDates: DateFmt? = null,
    /** `recurrence.indicator` (default R): what the `recur.indicator` column shows. */
    val recurIndicator: String? = null,
    val indicators: Indicators = Indicators(),
    /** `journal.time` marker texts: those annotations are bookkeeping and are left out of lists. */
    val journal: Journal? = null,
    /** The user's field transformations (`appearance.transformations`), run before a text is drawn as Markdown. */
    val transformations: List<Transformation> = emptyList(),
    /** `appearance.idFallback`: a task with no ID shows its short uuid, dimmed, rather than `-`. */
    val idFallback: Boolean = false,
    /** The taskrc's colours in force (the config's `colors`): what a cell's [CellLook.style] is taken from. */
    val colors: Map<String, Resolved> = emptyMap(),
    /**
     * The taskrc as the engine parsed it (the config's `config`). Given, the engine makes the rest of the context from it
     * and [report] (`tc_core::cells::Ctx::of`), as it does for every front end, and the dates, indicators, journal and
     * colours here are not read.
     */
    val config: ConfigBody? = null,
    /** The report shown, whose own `dateformat` comes first. */
    val report: String? = null,
)

/** The config sent back to the engine with every field, defaults too, as its reader takes them (a UDA's `type`). */
private val withDefaults = kotlinx.serialization.json.Json { encodeDefaults = true; ignoreUnknownKeys = true }

fun shortUuid(u: String): String = u.take(8)

/** A project path as its parts (`Home.Kitchen` is `Home` and `Kitchen`). */
fun projectSegments(path: String): List<String> = path.split('.')

private const val FORTNIGHT = 14L * 86_400

/**
 * The offsets the phone's zone had over the moments in the rows, as `[from, offset]` pairs: the engine writes the dates but
 * cannot ask the phone which offset applied, so it is told. Samples a fortnight apart, and finds the exact moment of a change
 * by halving.
 */
private fun offsetsFor(rows: List<Row>, ctx: Ctx, offsetAt: (Long) -> Int): JsonArray {
    var lo = ctx.now
    var hi = ctx.now
    fun see(t: Long?) {
        if (t == null) return
        lo = minOf(lo, t)
        hi = maxOf(hi, t)
    }
    for (r in rows) {
        listOf(r.entry, r.start, r.end, r.due, r.wait, r.scheduled, r.until, r.modified).forEach(::see)
        r.annotations.forEach { see(it.entry) }
    }
    val out = mutableListOf(lo to offsetAt(lo))
    var t = lo
    while (t < hi) {
        val next = minOf(t + FORTNIGHT, hi)
        val here = out.last().second
        if (offsetAt(next) != here) {
            var a = t
            var b = next
            while (b - a > 1) {
                val mid = (a + b) / 2
                if (offsetAt(mid) == here) a = mid else b = mid
            }
            out += b to offsetAt(b)
        }
        t = next
    }
    return buildJsonArray { out.forEach { (from, offset) -> add(buildJsonArray { add(JsonPrimitive(from)); add(JsonPrimitive(offset)) }) } }
}

private fun DateFmt?.json(): JsonElement =
    if (this == null) JsonNull else buildJsonObject { put("pattern", pattern); put("weekstart", weekstart) }

private fun Ctx.json(rows: List<Row>): JsonObject = buildJsonObject {
    put("now", now)
    put("tz", tz)
    put("offsets", offsetAt?.let { offsetsFor(rows, this@json, it) } ?: JsonArray(emptyList()))
    // The engine's view: the taskrc, the report, the appearance and the clock; it makes the context itself.
    if (config != null) {
        put("config", withDefaults.encodeToJsonElement(ConfigBody.serializer(), config))
        put("report", report)
        put("transformations", transformationsJson(transformations))
        put("id_fallback", JsonPrimitive(idFallback))
        return@buildJsonObject
    }
    put("udas", buildJsonObject { udas.forEach { (name, u) -> put(name, buildJsonObject { put("type", u.type); put("indicator", u.indicator); put("values", JsonArray(u.values.map { JsonPrimitive(it) })) }) } })
    put("dates", buildJsonObject { put("report", reportDates.json()); put("annotation", annotationDates.json()) })
    put("recur_indicator", recurIndicator)
    put("indicators", buildJsonObject { put("active", indicators.active); put("tag", indicators.tag); put("dependency", indicators.dependency) })
    put("journal", journal?.let { buildJsonObject { put("start", it.start); put("stop", it.stop) } } ?: JsonNull)
    put("transformations", transformationsJson(transformations))
    put("id_fallback", JsonPrimitive(idFallback))
    put("colors", engineJson.encodeToJsonElement(MapSerializer(String.serializer(), Resolved.serializer()), colors))
}

/** The cells of a table, and which of its columns have nothing in them. */
@Serializable
class Table(
    /** `cells[row][column]` */
    val cells: List<List<Cell>>,
    /** Per column: nothing in it for any row. Without `print.empty.columns` a table leaves such a column out. */
    val empty: List<Boolean>,
)

/** What every cell of a table shows, and which columns are empty: the engine works them out, all in one call. */
fun formatTable(columns: List<Column>, rows: List<Row>, ctx: Ctx): Table {
    if (rows.isEmpty() || columns.isEmpty()) return Table(rows.map { emptyList() }, columns.map { true })
    val rowsJson = engineJson.encodeToJsonElement(ListSerializer(Row.serializer()), rows)
    return engineJson.decodeFromJsonElement(Table.serializer(), callHelper("format_cells", colsJson(columns), rowsJson, ctx.json(rows)))
}

private fun colsJson(columns: List<Column>) = buildJsonArray {
    columns.forEach { c -> add(buildJsonObject { put("name", c.name); put("format", c.format); put("kind", c.kind) }) }
}

/**
 * Which columns show nothing in any row (for `print.empty.columns`), without making every row's cells: the engine's
 * `empty_columns`, for a table whose rows are made a few at a time ([rowCells]).
 */
fun emptyColumns(columns: List<Column>, rows: List<Row>, ctx: Ctx): List<Boolean> {
    if (rows.isEmpty() || columns.isEmpty()) return columns.map { true }
    val rowsJson = engineJson.encodeToJsonElement(ListSerializer(Row.serializer()), rows)
    return engineJson.decodeFromJsonElement(
        ListSerializer(Boolean.serializer()),
        callHelper("empty_columns", colsJson(columns), rowsJson, ctx.json(rows)),
    )
}

/** Just the cells of a table (see [formatTable]). */
fun formatCells(columns: List<Column>, rows: List<Row>, ctx: Ctx): List<List<Cell>> = formatTable(columns, rows, ctx).cells

/** How many rows are made at once: a screen's worth and more, so scrolling crosses into the engine now and then. */
const val CHUNK = 100

/** The rows of a report made so far, by their place, and its empty columns once asked. */
private class Made(val result: ReportResult, val ctx: Ctx) {
    val rows = HashMap<Int, List<Cell>>()
    var empty: List<Boolean>? = null
}

private val made = ArrayDeque<Made>()

/** What has been made of [result] with [ctx]: the last few reports are kept, as a screen is drawn again and again. */
private fun madeFor(result: ReportResult, ctx: Ctx): Made {
    made.firstOrNull { it.result === result && it.ctx == ctx }?.let { return it }
    val m = Made(result, ctx)
    made.addFirst(m)
    while (made.size > 6) made.removeLast()
    return m
}

/**
 * The cells of row [i] of [result], made as a screen reaches it: that row and the next ones not made yet, [CHUNK] at
 * most, in one crossing into the engine; each row once. A report of thousands makes only the rows drawn.
 */
fun rowCells(result: ReportResult, ctx: Ctx, i: Int): List<Cell> {
    val m = madeFor(result, ctx)
    m.rows[i]?.let { return it }
    val todo = (i until minOf(result.rows.size, i + CHUNK)).takeWhile { it !in m.rows }
    val cells = formatCells(result.columns, todo.map { result.rows[it] }, ctx)
    todo.forEachIndexed { k, at -> m.rows[at] = cells[k] }
    return m.rows[i].orEmpty()
}

/** The cells of a report's first rows (the first [CHUNK]), which a table's column widths are measured from. */
fun firstCells(result: ReportResult, ctx: Ctx): List<List<Cell>> =
    (0 until minOf(result.rows.size, CHUNK)).map { rowCells(result, ctx, it) }

/**
 * Which columns of a report's table are drawn: all of them with `print.empty.columns`, and in a table with no rows; otherwise (as
 * Taskwarrior does) those with something in them, as the engine says without making every row.
 */
fun shownColumns(result: ReportResult, ctx: Ctx): List<Int> {
    if (result.printEmptyColumns || result.rows.isEmpty()) return result.columns.indices.toList()
    val m = madeFor(result, ctx)
    val empty = m.empty ?: emptyColumns(result.columns, result.rows, ctx).also { m.empty = it }
    return result.columns.indices.filter { !empty[it] }
}

/** The cells of one row of [result], which a screen that draws a row at a time reads ([rowCells]). */
fun cellsOfRow(result: ReportResult, ctx: Ctx, row: Row): List<Cell> {
    val i = result.rows.indexOfFirst { it === row }
    return if (i >= 0) rowCells(result, ctx, i) else formatCells(result.columns, listOf(row), ctx)[0]
}

/** The states of a whole row, for styling it. */
fun rowClass(row: Row): String {
    val c = mutableListOf<String>()
    if (row.status == "completed" || row.status == "deleted") c += listOf("done", row.status)
    if (row.waiting) c += "waiting"
    if (row.blocked) c += "blocked"
    if (row.start != null && isOpen(row.status)) c += "active"
    return c.joinToString(" ")
}

/** A UDA's display label, falling back to its name. */
fun udaLabel(def: UdaDef): String = def.label?.takeIf { it.isNotEmpty() } ?: def.name

/**
 * A number as it is drawn: without the zeros a decimal ends in. `task import` stores a JSON number as Taskwarrior writes a
 * double (`0` as `0.000000`, `2.5` as `2.500000`), and a screen shows `0` and `2.5`; anything but a plain decimal is left as
 * it is. Only the drawing: the task and its exports keep what is stored. As the web app's `trimNumber`.
 */
fun trimNumber(text: String): String {
    val t = text.trim()
    return if (Regex("^-?\\d+\\.\\d+$").matches(t)) t.trimEnd('0').trimEnd('.') else text
}

