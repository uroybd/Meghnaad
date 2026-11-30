package me.utsob.meghnaad.app

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// The app's own settings (`settings.json`), kept beside the taskrc settings. The engine only checks that the text is a JSON
// object of a sensible size; the app reads it. It holds `taskCommands`, words you type (or tap) that stand for a whole
// command line, `boards` (see Boards.kt) and `homepage`, where the app opens (web/src/lib/appsettings.ts):
//
//   { "taskCommands": [ { "name": "fail", "command": "done outcome:fail", "icon": "circle-x" } ],
//     "boards": [ … ], "homepage": { "board": "week" },
//     "appearance": { "progress": { "progress": { "min": 0, "max": 100 } } } }

/** The most the engine saves. */
const val MAX_SETTINGS_BYTES = 64 * 1024

data class TaskCommand(
    /** The word that stands for [command]. */
    val name: String,
    /** What it stands for: a command line, with or without a filter of its own. */
    val command: String,
    /** A Lucide icon, by its name (`circle-x`), for the buttons that run it. */
    val icon: String? = null,
    /** What the menus call it ([commandLabel]); the name, made words, without one. */
    val label: String? = null,
)

/**
 * What a menu calls a task command (or an alias in the menus): its label, else its name as words, each run of `_`, `-` or `.` a
 * space and the first letter upper case (`kanban_next` → `Kanban next`), as a board control without a label is ([rangeLabel];
 * appsettings.ts `commandLabel`).
 */
fun commandLabel(c: TaskCommand): String =
    c.label?.trim()?.takeIf { it.isNotEmpty() }
        ?: c.name.replace(Regex("[_.-]+"), " ").trim().replaceFirstChar { it.uppercase() }

/** The page the app opens on: a report, a board or a kanban, one of them. Nothing set is `next`. */
data class Homepage(val report: String? = null, val board: String? = null, val kanban: String? = null) {
    /** What it names, whichever kind it is. */
    val name: String get() = report ?: board ?: kanban ?: ""
}

/** A saved `homepage` that is a report, a board or a kanban, one of the three; anything else is no choice. */
fun parseHomepage(v: JsonElement?): Homepage? {
    val o = v as? JsonObject ?: return null
    if (o.size != 1) return null
    val (kind, value) = o.entries.first()
    val name = value.text()?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    return when (kind) {
        "report" -> Homepage(report = name)
        "board" -> Homepage(board = name)
        "kanban" -> Homepage(kanban = name)
        else -> null
    }
}

/** A UDA shown as a progress bar: the value at which the bar is empty and the value at which it is full. */
data class Progress(val min: Double, val max: Double) {
    /** How far along [value] is, from 0 (at or under [min]) to 1 (at or over [max]). */
    fun fraction(value: Double): Float = if (value.isNaN()) 0f else ((value - min) / (max - min)).coerceIn(0.0, 1.0).toFloat()

    /** Why this can't be the range of a bar, or null. */
    fun problem(): String? = when {
        !min.isFinite() || !max.isFinite() -> "min and max must be numbers"
        min >= max -> "min must be less than max"
        else -> null
    }
}

/**
 * A rule run on a text field before it is drawn as Markdown (`tc_core::transform`). [kind] says what it does: none is
 * `regex`, where [match] is a regex and [replace] may use `$1` and `${name}`; `case` rewrites the words written as [from] in
 * the [to] case; `trim`; `truncate` to [length] characters; `affix` puts [prefix] and [suffix] around the text. [fields]
 * names where it runs (`description`, `annotations` or a string UDA).
 */
data class Transformation(
    val match: String = "",
    val replace: String = "",
    val fields: List<String> = emptyList(),
    /** A Taskwarrior filter: the rule runs only on the tasks it matches (spec 0030). */
    val condition: String? = null,
    /** With a condition: the UUIDs of the tasks it matches, filled in by the store ([Store.rules]). Never saved. */
    val tasks: List<String>? = null,
    val kind: String? = null,
    val from: String? = null,
    val to: String? = null,
    val length: Long? = null,
    val prefix: String? = null,
    val suffix: String? = null,
) {
    /** Only the keys its kind uses, as `settings.json` keeps it (`Rule::to_json` in the engine, `transformationJson` on the web). */
    fun normalized(): Transformation {
        val base = Transformation(fields = fields, condition = condition?.trim()?.ifEmpty { null }, tasks = tasks)
        return when (val k = kind?.takeIf { it != "regex" }) {
            null -> base.copy(match = match, replace = replace)
            "case" -> base.copy(kind = k, from = from ?: "any", to = to ?: "")
            "truncate" -> base.copy(kind = k, length = length)
            "affix" -> base.copy(kind = k, prefix = prefix ?: "", suffix = suffix ?: "")
            else -> base.copy(kind = k)
        }
    }
}

/** The kinds of transformation, in the order the form offers them, with what the form calls them. */
val TRANSFORM_KINDS = listOf(
    "regex" to "Find and replace",
    "case" to "Change case",
    "trim" to "Trim spaces",
    "truncate" to "Cut short",
    "affix" to "Add before and after",
)

/** How the words a case rule rewrites may be written now; `any` is any of the last four. */
val CASE_FROM = listOf(
    "any" to "Any of these",
    "words" to "Words (the whole text)",
    "camel" to "camelCase",
    "pascal" to "PascalCase",
    "snake" to "snake_case",
    "kebab" to "kebab-case",
)

/** How a case rule writes them. */
val CASE_TO = listOf(
    "lower" to "lower case",
    "upper" to "UPPER CASE",
    "title" to "Title Case",
    "sentence" to "Sentence case",
    "camel" to "camelCase",
    "pascal" to "PascalCase",
    "snake" to "snake_case",
    "kebab" to "kebab-case",
    "constant" to "CONSTANT_CASE",
)

/** How the app draws things, kept in `settings.json` under `appearance`. */
data class Appearance(
    /** The numeric UDAs shown as progress bars in reports, by name. */
    val progress: Map<String, Progress> = emptyMap(),
    /** The field transformations, in the order they run. */
    val transformations: List<Transformation> = emptyList(),
    /** `idFallback`: a task with no ID (done, deleted) shows its short uuid, dimmed, rather than `task`'s `-`. */
    val idFallback: Boolean = false,
    /** `cardIcons`: a card (the report's, a kanban's) shows Taskwarrior's fields by an icon, and a UDA as a pill. */
    val cardIcons: Boolean = false,
    /** `udaIcons`: the Lucide icon a card shows for a UDA, by the UDA's name, while `cardIcons` is on, in place of its label. */
    val udaIcons: Map<String, String> = emptyMap(),
)

/** The icons a UDA may have (web/src/lib/udaIcons.json, copied by scripts/gen-lucide.mjs): the terminal app draws each too. */
val UDA_ICON_SET: List<String> by lazy {
    runCatching { engineJson.parseToJsonElement(readResource("/udaIcons.json") ?: "[]").jsonArray.map { it.jsonPrimitive.content } }
        .getOrElse { emptyList() }
}

val DEFAULT_PROGRESS = Progress(0.0, 100.0)

/** The valid part of a saved `appearance`, and what is wrong with the rest, one line each. */
fun parseAppearance(v: JsonElement?): Pair<Appearance, List<String>> {
    if (v == null) return Appearance() to emptyList()
    val o = v as? JsonObject ?: return Appearance() to listOf(APPEARANCE_NOT_OBJECT)
    val (rules, ruleErrors) = parseTransformations(o["transformations"])
    val fallbackValue = o["idFallback"]
    val fallback = (fallbackValue as? JsonPrimitive)?.takeIf { !it.isString }?.content?.toBooleanStrictOrNull()
    val fallbackErrors = if (fallbackValue != null && fallback == null) listOf("appearance.idFallback must be true or false") else emptyList()
    val idFallback = fallback ?: false
    val iconsValue = o["cardIcons"]
    val icons = (iconsValue as? JsonPrimitive)?.takeIf { !it.isString }?.content?.toBooleanStrictOrNull()
    val cardIcons = icons ?: false
    val (udaIcons, udaIconErrors) = parseUdaIcons(o["udaIcons"])
    val flagErrors = fallbackErrors + (if (iconsValue != null && icons == null) listOf("appearance.cardIcons must be true or false") else emptyList()) +
        udaIconErrors
    val list = o["progress"]
        ?: return Appearance(transformations = rules, idFallback = idFallback, cardIcons = cardIcons, udaIcons = udaIcons) to ruleErrors + flagErrors
    val bars = list as? JsonObject
        ?: return Appearance(transformations = rules, idFallback = idFallback, cardIcons = cardIcons, udaIcons = udaIcons) to
            ruleErrors + flagErrors + PROGRESS_NOT_OBJECT
    val errors = (ruleErrors + flagErrors).toMutableList()
    val out = LinkedHashMap<String, Progress>()
    for ((name, r) in bars) {
        val at = "appearance.progress.$name"
        val range = r as? JsonObject
        if (range == null) {
            errors += "$at: must be { \"min\": …, \"max\": … }"
            continue
        }
        val min = range["min"]?.let { (it as? JsonPrimitive)?.takeIf { p -> !p.isString }?.content?.toDoubleOrNull() ?: Double.NaN } ?: DEFAULT_PROGRESS.min
        val max = range["max"]?.let { (it as? JsonPrimitive)?.takeIf { p -> !p.isString }?.content?.toDoubleOrNull() ?: Double.NaN } ?: DEFAULT_PROGRESS.max
        val p = Progress(min, max)
        val bad = p.problem()
        if (bad != null) errors += "$at: $bad" else out[name] = p
    }
    return Appearance(out, rules, idFallback, cardIcons, udaIcons) to errors
}

/** `appearance.udaIcons`: a Lucide name for each UDA, and what is wrong with the rest (appsettings.ts parseAppearance). */
private fun parseUdaIcons(v: JsonElement?): Pair<Map<String, String>, List<String>> {
    if (v == null) return emptyMap<String, String>() to emptyList()
    val o = v as? JsonObject ?: return emptyMap<String, String>() to listOf("appearance.udaIcons must be an object: { \"<uda>\": \"<icon>\" }")
    val out = LinkedHashMap<String, String>()
    val errors = mutableListOf<String>()
    for ((name, icon) in o) {
        val s = (icon as? JsonPrimitive)?.takeIf { it.isString }?.content
        if (s != null && ICON_NAME.matches(s)) out[name] = s else errors += "appearance.udaIcons.$name: must be a Lucide icon name such as \"gauge\""
    }
    return out to errors
}

/**
 * The well-formed transformations, and what is wrong with the rest. Only the shape is checked here; whether a pattern
 * compiles and the fields exist is the engine's to say ([transformProblems]), and such a rule is kept so it can be fixed.
 */
fun parseTransformations(v: JsonElement?): Pair<List<Transformation>, List<String>> {
    if (v == null) return emptyList<Transformation>() to emptyList()
    val list = v as? JsonArray ?: return emptyList<Transformation>() to
        listOf(TRANSFORMATIONS_NOT_LIST)
    val out = mutableListOf<Transformation>()
    val errors = mutableListOf<String>()
    list.forEachIndexed { i, r ->
        val at = "appearance.transformations[$i]"
        val o = r as? JsonObject
        fun text(key: String): String? = o?.get(key)?.let { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content }
        fun textOrNone(key: String) = o?.get(key) == null || text(key) != null
        val kind = text("kind")
        val regex = o?.get("kind") == null || kind == "regex"
        val match = text("match")
        val replace = o?.get("replace").let { if (it == null) "" else text("replace") }
        val fields = (o?.get("fields") as? JsonArray)?.map { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content }
        val condition = o?.get("condition")
        val trimmed = (condition as? JsonPrimitive)?.takeIf { it.isString }?.content?.trim()?.ifEmpty { null }
        val lengthValue = o?.get("length")
        val length = (lengthValue as? JsonPrimitive)?.takeIf { !it.isString }?.content?.toLongOrNull()?.takeIf { it >= 0 }
        when {
            regex && (match == null || replace == null) -> errors += "$at: must be { \"match\": \"…\", \"replace\": \"…\", \"fields\": [ … ] }"
            !regex && (kind == null || !listOf("from", "to", "prefix", "suffix").all(::textOrNone)) ->
                errors += "$at: kind, from, to, prefix and suffix must be text"
            lengthValue != null && length == null -> errors += "$at: length must be a whole number"
            fields == null || fields.any { it == null } -> errors += "$at: fields must be a list of field names"
            condition != null && (condition as? JsonPrimitive)?.isString != true -> errors += "$at: condition must be a Taskwarrior filter, as text"
            else -> out += Transformation(
                match ?: "", replace ?: "", fields.filterNotNull(), trimmed,
                kind = kind, from = text("from"), to = text("to"), length = length, prefix = text("prefix"), suffix = text("suffix"),
            ).normalized()
        }
    }
    return out to errors
}

class ParsedSettings(
    /** Every top-level key as it was, so what this app does not know about is kept when it saves. */
    val raw: JsonObject,
    /** The valid task commands, in order. */
    val commands: List<TaskCommand>,
    /** What is wrong, one line each; a command with a problem is left out. */
    val errors: List<String>,
    /** The valid boards, in order, as the engine tidied them. */
    val boards: List<Board> = emptyList(),
    /** What is wrong with the boards; a board or section with a problem is left out. */
    val boardErrors: List<String> = emptyList(),
    /** Where the app opens, if the settings say. */
    val homepage: Homepage? = null,
    /** How the app draws things (the valid part of `appearance`). */
    val appearance: Appearance = Appearance(),
    /** What is wrong with `appearance`, one line each. */
    val appearanceErrors: List<String> = emptyList(),
    /** The kanbans (spec 0026): whether they are on, and the valid ones. */
    val kanban: KanbanSettings = KanbanSettings(),
    /** What is wrong with `kanban`, one line each; a kanban with a problem is left out. */
    val kanbanErrors: List<String> = emptyList(),
    /** The icon chosen for each taskrc alias, by its name (one whose alias is not in the taskrc is kept, and unused). */
    val aliasIcons: Map<String, String> = emptyMap(),
)

/** A Lucide icon's name: lower case words joined by dashes (`circle-x`, `arrow-up-0-1`). */
val ICON_NAME = Regex("^[a-z0-9]+(-[a-z0-9]+)*$")

/**
 * Why [name] cannot be a task command, or null. It has to be one word that cannot be taken for part of a filter (a number,
 * `+tag`, `attribute:value`), because the line is read word by word. Nor can it be a word `task` would run as a command
 * (spec 0032): Taskwarrior's own, a unique abbreviation of one (`sync`), a report ([config]'s, else the default ones),
 * tasksh's `review`, or a console's own word; a label can say the same (appsettings.ts `nameProblem`).
 */
fun nameProblem(name: String, config: ConfigBody? = null): String? {
    if (name.isEmpty()) return "needs a name"
    if (name.any { it.isWhitespace() }) return "a name is one word (no spaces)"
    if (Regex("^[+\\-/(]").containsMatchIn(name) || Regex("[:='\"]").containsMatchIn(name)) {
        return "a name can’t start with + - / ( or contain : = or quotes"
    }
    if (Regex("^[\\d,.]+$").matches(name)) return "a name can’t be a number"
    if (name == "task" || name == "--") return "‘$name’ can’t be a name"
    val runs = if (name in CONSOLE_WORDS) name else commandNamed(name, config) ?: return null
    val label = "give it another name (its label can still say “${commandLabel(TaskCommand(name, ""))}”)"
    return if (runs == name) "‘$name’ is a command already: $label" else "‘$name’ runs the command $runs: $label"
}

/** The consoles' own words, answered before anything is sent (`clear` empties the scrollback). */
private val CONSOLE_WORDS = setOf("clear", "cls")

/** The command [word] would run, by the engine (`tc_core::helpers::command_named`), with [config]'s reports and settings. */
private fun commandNamed(word: String, config: ConfigBody?): String? {
    val cfg = config?.let { c ->
        buildJsonObject {
            put("reports", buildJsonObject { for (r in c.reports.keys) put(r, buildJsonObject { put("name", r) }) })
            put("settings", buildJsonObject { for ((k, v) in c.settings) put(k, v) })
        }
    } ?: JsonNull
    return (callHelper("command_named", JsonPrimitive(word), cfg) as? JsonPrimitive)?.takeIf { it.isString }?.content
}

/** Why what a command stands for is not a command line (`done &&` has nothing after the `&&`), or null. */
fun commandProblem(command: String): String? {
    if (command.isBlank()) return "needs a command"
    return try {
        splitChain(command)
        null
    } catch (e: ChainError) {
        e.message
    }
}

private fun JsonElement.text(): String? = (this as? JsonPrimitive)?.takeIf { it.isString }?.content

fun parseSettings(text: String): ParsedSettings {
    val none = ParsedSettings(JsonObject(emptyMap()), emptyList(), emptyList())
    if (text.isBlank()) return none
    val value = try {
        Json.parseToJsonElement(text)
    } catch (e: Exception) {
        return ParsedSettings(none.raw, emptyList(), listOf("Not valid JSON: ${e.message}"))
    }
    if (value !is JsonObject) {
        return ParsedSettings(none.raw, emptyList(), listOf(NOT_SETTINGS))
    }
    val homepage = parseHomepage(value["homepage"])
    val (appearance, appearanceErrors) = parseAppearance(value["appearance"])
    val (kanban, kanbanErrors) = parseKanban(value["kanban"])
    val normalized = value["boards"]?.let { normalizeBoards(it) }
    val boards = normalized?.boards ?: emptyList()
    val boardErrors = normalized?.errors ?: emptyList()
    val aliasIcons = LinkedHashMap<String, String>()
    val aliasErrors = mutableListOf<String>()
    when (val icons = value["aliasIcons"]) {
        null -> {}
        !is JsonObject -> aliasErrors += ALIAS_ICONS_NOT_OBJECT
        else -> for ((name, icon) in icons) {
            val t = icon.text()
            if (t != null && ICON_NAME.matches(t)) aliasIcons[name] = t
            else aliasErrors += "aliasIcons.$name: must be a Lucide icon name such as \"bell\""
        }
    }
    val list = value["taskCommands"]
        ?: return ParsedSettings(value, emptyList(), aliasErrors, boards, boardErrors, homepage, appearance, appearanceErrors, kanban, kanbanErrors, aliasIcons)
    if (list !is JsonArray) {
        return ParsedSettings(value, emptyList(), aliasErrors + "taskCommands must be a list", boards, boardErrors, homepage, appearance, appearanceErrors, kanban, kanbanErrors, aliasIcons)
    }
    val errors = aliasErrors
    val commands = mutableListOf<TaskCommand>()
    val seen = HashSet<String>()
    list.forEachIndexed { i, c ->
        val at = "taskCommands[$i]"
        if (c !is JsonObject) {
            errors += "$at: must be { \"name\": …, \"command\": … }"
            return@forEachIndexed
        }
        val name = c["name"]?.text()
        if (name == null) {
            errors += "$at: name must be text"
            return@forEachIndexed
        }
        nameProblem(name)?.let {
            errors += "$at (${name.ifEmpty { "no name" }}): $it"
            return@forEachIndexed
        }
        val command = c["command"]?.text()
        val wrong = if (command == null) "needs a command" else commandProblem(command)
        if (command == null || wrong != null) {
            errors += "$at ($name): $wrong"
            return@forEachIndexed
        }
        val iconElement = c["icon"]
        val icon = iconElement?.text()
        if (iconElement != null && (icon == null || !ICON_NAME.matches(icon))) {
            errors += "$at ($name): icon must be a Lucide icon name such as \"circle-x\""
            return@forEachIndexed
        }
        if (!seen.add(name)) {
            errors += "$at: there is already a command named $name"
            return@forEachIndexed
        }
        // A label that isn't text is said, and the command is used without it.
        val labelElement = c["label"]
        val label = labelElement?.text()
        if (labelElement != null && label == null) errors += "$at ($name): label must be text"
        commands += TaskCommand(name, command.trim(), icon, label?.takeIf { it.isNotBlank() })
    }
    return ParsedSettings(value, commands, errors, boards, boardErrors, homepage, appearance, appearanceErrors, kanban, kanbanErrors, aliasIcons)
}

private val pretty = Json { prettyPrint = true; prettyPrintIndent = "  " }

/** `settings.json` as the app writes it. */
fun serializeSettings(raw: JsonObject): String = pretty.encodeToString(JsonObject.serializer(), raw) + "\n"

// Saving changes only what was edited (spec 0009; web/src/lib/appsettings.ts). A save is a three-way merge ([mergeSettings]):
// the file as it is, what this app understood of it (the same save made with what was read, unchanged), and the save with
// the edit. A key this app doesn't know, at any depth, and an entry it couldn't read are in the file but not in what it
// understood, so they stay; what it understood and the edit took out goes. Tested against the same cases as the web app and
// the terminal app (`fixtures/settings-kept.json`).

/** One text for a value, whatever order its keys are in. */
private fun canon(v: JsonElement?): String = when (v) {
    null -> "null"
    is JsonObject -> v.keys.sorted().joinToString(",", "{", "}") { "${JsonPrimitive(it)}:${canon(v[it])}" }
    is JsonArray -> v.joinToString(",", "[", "]") { canon(it) }
    else -> v.toString()
}

/** What an entry of a list is known by: its `id`, else its `name`, else nothing. */
private fun entryKey(v: JsonElement): String? {
    val o = v as? JsonObject ?: return null
    o["id"]?.text()?.let { return "id:$it" }
    o["name"]?.text()?.let { return "name:$it" }
    return null
}

/** Whether [old] is the entry [base] was read from: what both have is the same (reading may add a default). */
private fun readFrom(old: JsonElement, base: JsonElement): Boolean {
    if (old !is JsonObject || base !is JsonObject) return canon(old) == canon(base)
    return base.keys.all { k -> k !in old || canon(old[k]) == canon(base[k]) }
}

private fun mergeList(old: JsonArray, base: JsonArray, next: JsonArray): JsonArray {
    // Which entry of the file each entry understood was read from: the same id or name, else the next one like it.
    val used = HashSet<Int>()
    var after = 0
    val source = base.map { b ->
        val key = entryKey(b)
        val at = if (key != null) {
            old.indices.firstOrNull { it !in used && entryKey(old[it]) == key } ?: -1
        } else {
            old.indices.firstOrNull { it >= after && it !in used && entryKey(old[it]) == null && readFrom(old[it], b) } ?: -1
        }
        if (at >= 0) {
            used += at
            if (key == null) after = at + 1
        }
        at
    }
    // Which entry understood each entry saved is: the same id or name, else the same place among those with neither.
    val keyless = base.indices.filter { entryKey(base[it]) == null }
    var nth = 0
    val out = next.map { n ->
        val key = entryKey(n)
        val j = if (key != null) base.indexOfFirst { entryKey(it) == key } else keyless.getOrElse(nth++) { -1 }
        val from = if (j >= 0) source[j] else -1
        if (from >= 0) mergeSettings(old[from], base[j], n) else n
    }.toMutableList()
    // What this app couldn't read stays where it was.
    old.forEachIndexed { i, o -> if (i !in used) out.add(minOf(i, out.size), o) }
    return JsonArray(out)
}

/**
 * [next] (the file as this app would write it with the edit) laid over [old] (the file as it is), where [base] is the file
 * as this app would write it without the edit. What is in [old] and not in [base] is kept: a key this app doesn't know, an
 * entry it couldn't read. What is in [base] and not in [next] was taken out. Lists are matched entry by entry (by `id`,
 * else `name`, else place), so an entry keeps the keys this app doesn't know.
 */
fun mergeSettings(old: JsonElement, base: JsonElement?, next: JsonElement): JsonElement {
    if (old is JsonObject && next is JsonObject) {
        val understood = base as? JsonObject ?: JsonObject(emptyMap())
        val out = LinkedHashMap<String, JsonElement>()
        for ((k, v) in old) {
            val n = next[k]
            when {
                n != null -> out[k] = mergeSettings(v, understood[k], n)
                k !in understood -> out[k] = v
                // Taken out: only what was understood of it goes.
                v is JsonObject -> mergeSettings(v, understood[k], JsonObject(emptyMap())).let { if ((it as JsonObject).isNotEmpty()) out[k] = it }
                v is JsonArray -> mergeSettings(v, understood[k], JsonArray(emptyList())).let { if ((it as JsonArray).isNotEmpty()) out[k] = it }
            }
        }
        for ((k, v) in next) if (k !in old) out[k] = v
        return JsonObject(out)
    }
    if (old is JsonArray && next is JsonArray) return mergeList(old, base as? JsonArray ?: JsonArray(emptyList()), next)
    return next
}

private fun written(v: JsonElement): String = pretty.encodeToString(JsonElement.serializer(), v) + "\n"

/** [raw] read again, as this app reads it, for what it understood of the file. */
private fun reread(raw: JsonObject) = parseSettings(raw.toString())

// Each save is built twice: with what was read (`read`: true, which also writes the empty lists and sections that were in
// the file, since they were understood too) and with the edit.

private fun withCommands(raw: JsonObject, commands: List<TaskCommand>, read: Boolean = false) = buildJsonObject {
    for ((k, v) in raw) if (k != "taskCommands") put(k, v)
    if (commands.isNotEmpty() || (read && raw["taskCommands"] is JsonArray)) {
        put(
            "taskCommands",
            JsonArray(
                commands.map { c ->
                    buildJsonObject {
                        put("name", JsonPrimitive(c.name))
                        put("command", JsonPrimitive(c.command))
                        c.icon?.let { put("icon", JsonPrimitive(it)) }
                        c.label?.trim()?.takeIf { it.isNotEmpty() }?.let { put("label", JsonPrimitive(it)) }
                    }
                },
            ),
        )
    }
}

private fun withAliasIcons(raw: JsonObject, icons: Map<String, String>, read: Boolean = false) = buildJsonObject {
    for ((k, v) in raw) if (k != "aliasIcons") put(k, v)
    if (icons.isNotEmpty() || (read && raw["aliasIcons"] is JsonObject)) {
        put("aliasIcons", JsonObject(icons.mapValues { JsonPrimitive(it.value) }))
    }
}

/** The text to save: `taskCommands` and `aliasIcons` as given, and everything else in the file as it was. */
fun serializeSettings(raw: JsonObject, commands: List<TaskCommand>, aliasIcons: Map<String, String> = reread(raw).aliasIcons): String {
    val was = reread(raw)
    val base = withAliasIcons(withCommands(raw, was.commands, read = true), was.aliasIcons, read = true)
    return written(mergeSettings(raw, base, withAliasIcons(withCommands(raw, commands), aliasIcons)))
}

private fun withBoards(raw: JsonObject, boards: List<Board>, homepage: Homepage?, setHomepage: Boolean, read: Boolean = false) = buildJsonObject {
    for ((k, v) in raw) if (k != "boards" && k != "boardsVersion" && !(setHomepage && k == "homepage")) put(k, v)
    if (setHomepage && homepage != null) put("homepage", homepageJson(homepage))
    if (boards.isNotEmpty() || (read && raw["boards"] is JsonArray)) {
        put("boardsVersion", JsonPrimitive(1))
        put("boards", boardsToJson(boards))
    }
}

/**
 * The text to save: `boards` as given (none leaves the key out), and everything else in the file as it was. With
 * [setHomepage], `homepage` is [homepage] (none takes it out); without, it is left as it was, so a board whose slug changed
 * can take the home page with it in the same write.
 */
fun serializeBoards(raw: JsonObject, boards: List<Board>, homepage: Homepage? = null, setHomepage: Boolean = false): String {
    val out = mergeSettings(raw, withBoards(raw, reread(raw).boards, null, false, read = true), withBoards(raw, boards, homepage, setHomepage))
    return written(withoutLegacyRanges(if (setHomepage) withHome(out, homepage) else out, boards.map { it.id }.toSet()))
}

/**
 * The boards in [file] saved here without their `ranges`: reading moves a board's date ranges into its `controls`, which it
 * writes, so the old key, kept by the merge, would name them twice.
 */
fun withoutLegacyRanges(file: JsonElement, ids: Set<String>): JsonElement {
    val o = file as? JsonObject ?: return file
    val list = o["boards"] as? JsonArray ?: return file
    val boards = list.map { b ->
        if (b is JsonObject && b["id"]?.text() in ids && "ranges" in b) JsonObject(b - "ranges") else b
    }
    return JsonObject(o + ("boards" to JsonArray(boards)))
}

private fun withHomepage(raw: JsonObject, homepage: Homepage?) = buildJsonObject {
    for ((k, v) in raw) if (k != "homepage") put(k, v)
    if (homepage != null) put("homepage", homepageJson(homepage))
}

/** [file] with `homepage` exactly as chosen: it is one of two shapes, so nothing of an unreadable one is kept in it. */
private fun withHome(file: JsonElement, homepage: Homepage?): JsonElement {
    val o = file as? JsonObject ?: return file
    val out = LinkedHashMap(o)
    if (homepage != null) out["homepage"] = homepageJson(homepage) else out.remove("homepage")
    return JsonObject(out)
}

/** The text to save: `homepage` as given (none takes the key out), and everything else in the file as it was. */
fun serializeHomepage(raw: JsonObject, homepage: Homepage?): String =
    written(withHome(mergeSettings(raw, withHomepage(raw, reread(raw).homepage), withHomepage(raw, homepage)), homepage))

internal fun homepageJson(h: Homepage): JsonObject = buildJsonObject {
    h.report?.let { put("report", JsonPrimitive(it)) }
    h.board?.let { put("board", JsonPrimitive(it)) }
    h.kanban?.let { put("kanban", JsonPrimitive(it)) }
}

private fun withAppearance(raw: JsonObject, appearance: Appearance, read: Boolean = false) = buildJsonObject {
    for ((k, v) in raw) if (k != "appearance") put(k, v)
    val was = raw["appearance"] as? JsonObject
    val there = read && was != null
    val bars = appearance.progress.isNotEmpty() || (there && was?.get("progress") is JsonObject)
    val rules = appearance.transformations.isNotEmpty() || (there && was?.get("transformations") is JsonArray)
    val fallback = appearance.idFallback || (there && (was?.get("idFallback") as? JsonPrimitive)?.content?.toBooleanStrictOrNull() != null)
    val icons = appearance.cardIcons || (there && (was?.get("cardIcons") as? JsonPrimitive)?.content?.toBooleanStrictOrNull() != null)
    val udaIcons = appearance.udaIcons.isNotEmpty() || (there && was?.get("udaIcons") is JsonObject)
    if (bars || rules || fallback || icons || udaIcons || there) {
        put(
            "appearance",
            buildJsonObject {
                if (bars) {
                    put(
                        "progress",
                        buildJsonObject {
                            for ((name, p) in appearance.progress) {
                                put(name, buildJsonObject { put("min", number(p.min)); put("max", number(p.max)) })
                            }
                        },
                    )
                }
                if (rules) put("transformations", transformationsJson(appearance.transformations))
                if (fallback) put("idFallback", JsonPrimitive(appearance.idFallback))
                if (icons) put("cardIcons", JsonPrimitive(appearance.cardIcons))
                if (udaIcons) put("udaIcons", buildJsonObject { for ((k, i) in appearance.udaIcons) put(k, JsonPrimitive(i)) })
            },
        )
    }
}

/** The text to save: `appearance` as given (nothing chosen takes the key out), and everything else in the file as it was. */
fun serializeAppearance(raw: JsonObject, appearance: Appearance): String =
    written(mergeSettings(raw, withAppearance(raw, reread(raw).appearance, read = true), withAppearance(raw, appearance)))

private fun withKanban(raw: JsonObject, kanban: KanbanSettings, read: Boolean = false) = buildJsonObject {
    for ((k, v) in raw) if (k != "kanban") put(k, v)
    if (kanban.enabled || kanban.setup != null || kanban.kanbans.isNotEmpty() || (read && raw["kanban"] is JsonObject)) put("kanban", kanbanJson(kanban))
}

/** The text to save: `kanban` as given, and everything else in the file as it was. */
fun serializeKanban(raw: JsonObject, kanban: KanbanSettings): String =
    written(mergeSettings(raw, withKanban(raw, reread(raw).kanban, read = true), withKanban(raw, kanban)))

/** What is wrong with a `settings.json`, as a linter says it: an error stops it being saved, a warning doesn't. */
data class Lint(val errors: List<String>, val warnings: List<String>)

private val OBJECT_KEYS = listOf("homepage", "appearance", "kanban", "keys", "web", "mobile", "tui", "aliasIcons")
private val LIST_KEYS = listOf("taskCommands", "boards")
private const val ALIAS_ICONS_NOT_OBJECT = "aliasIcons must be an object: { \"<alias>\": \"<icon>\" }"
private const val NOT_SETTINGS = "The settings must be a JSON object: { \"taskCommands\": [ … ] }"
private const val APPEARANCE_NOT_OBJECT = "appearance must be an object: { \"progress\": { … } }"
private const val PROGRESS_NOT_OBJECT = "appearance.progress must be an object: { \"<uda>\": { \"min\": 0, \"max\": 100 } }"
private const val TRANSFORMATIONS_NOT_LIST = "appearance.transformations must be a list: [ { \"match\": …, \"replace\": …, \"fields\": [ … ] } ]"
private val SHAPES = Regex("^(boards must be a list|board \\d+: not an object|taskCommands must be a list|kanban must be an object.*|kanban\\.(kanbans|columns) must be a list)$")

/**
 * Lint [text] as `settings.json` (web/src/lib/appsettings.ts `lintSettings`). Errors: not JSON, not an object, over 64 KB,
 * or a known key in the wrong shape. Warnings: everything this app can't use, which is kept in the file, and what [more]
 * says (the keys' problems).
 */
fun lintSettings(text: String, more: (JsonObject) -> List<String> = { emptyList() }): Lint {
    val errors = mutableListOf<String>()
    val size = text.encodeToByteArray().size
    if (size > MAX_SETTINGS_BYTES) errors += "The file is ${(size + 1023) / 1024} KB; settings.json holds at most ${MAX_SETTINGS_BYTES / 1024} KB."
    if (text.isNotBlank()) {
        val value = try {
            Json.parseToJsonElement(text)
        } catch (e: Exception) {
            return Lint(errors + "Not valid JSON: ${e.message}", emptyList())
        }
        if (value !is JsonObject) return Lint(errors + NOT_SETTINGS, emptyList())
    }
    val read = parseSettings(text)
    val raw = read.raw
    for (k in OBJECT_KEYS) {
        // A device's own `"homepage": null` is next, over everyone's home page.
        if (k == "homepage" && raw[k] is JsonNull) continue
        if (k in raw && raw[k] !is JsonObject) {
            errors += when (k) {
                "appearance" -> APPEARANCE_NOT_OBJECT
                "aliasIcons" -> ALIAS_ICONS_NOT_OBJECT
                else -> "$k must be an object"
            }
        }
    }
    for (k in LIST_KEYS) if (k in raw && raw[k] !is JsonArray) errors += "$k must be a list"
    (raw["appearance"] as? JsonObject)?.let { a ->
        if ("progress" in a && a["progress"] !is JsonObject) errors += PROGRESS_NOT_OBJECT
        if ("transformations" in a && a["transformations"] !is JsonArray) errors += TRANSFORMATIONS_NOT_LIST
    }
    (raw["boards"] as? JsonArray)?.forEachIndexed { i, b ->
        if (b !is JsonObject) errors += "boards[$i] must be an object"
        else if (b["sections"] !is JsonArray) errors += "boards[$i]${b["id"]?.text()?.let { " ($it)" } ?: ""}: needs a sections list"
    }
    (raw["kanban"] as? JsonObject)?.let { k ->
        if ("kanbans" in k && k["kanbans"] !is JsonArray) errors += "kanban.kanbans must be a list"
        if ("columns" in k && k["columns"] !is JsonArray) errors += "kanban.columns must be a list"
    }
    val said = errors.toSet()
    val warnings = (read.errors + read.appearanceErrors + read.boardErrors + read.kanbanErrors + more(raw)).filter { it !in said && !SHAPES.matches(it) }
    return Lint(errors, warnings)
}

/** The rules as `settings.json` and the engine take them (`tasks` only for the engine: a saved rule never has them). */
fun transformationsJson(rules: List<Transformation>): JsonArray = buildJsonArray {
    for (rule in rules) {
        val r = rule.normalized()
        add(
            buildJsonObject {
                r.kind?.let { put("kind", it) }
                when (r.kind) {
                    null -> {
                        put("match", r.match)
                        put("replace", r.replace)
                    }
                    "case" -> {
                        put("from", r.from)
                        put("to", r.to)
                    }
                    "truncate" -> put("length", r.length?.let(::JsonPrimitive) ?: JsonNull)
                    "affix" -> {
                        put("prefix", r.prefix)
                        put("suffix", r.suffix)
                    }
                }
                put("fields", JsonArray(r.fields.map(::JsonPrimitive)))
                r.condition?.let { put("condition", it) }
                r.tasks?.let { put("tasks", JsonArray(it.map(::JsonPrimitive))) }
            },
        )
    }
}

/** A number the way the web writes it: `100`, not `100.0`. */
private fun number(d: Double): JsonPrimitive = if (d == kotlin.math.floor(d) && kotlin.math.abs(d) < 1e15) JsonPrimitive(d.toLong()) else JsonPrimitive(d)
