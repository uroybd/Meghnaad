package me.utsob.meghnaad.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

/** A transformation as typed, with a key of its own for the list. */
data class RuleDraft(
    val key: Int,
    val match: String,
    val replace: String,
    val fields: List<String>,
    val condition: String = "",
    val kind: String = "regex",
    val from: String = "any",
    val to: String = "",
    /** As typed, so a half-typed number is not lost. */
    val length: String = "",
    val prefix: String = "",
    val suffix: String = "",
) {
    fun rule() = Transformation(
        match, replace, fields, condition,
        kind = kind, from = from, to = to, length = length.trim().toLongOrNull(), prefix = prefix, suffix = suffix,
    ).normalized()
}

/**
 * How the app draws things, kept in `settings.json` (AppearancePanel.svelte): the numeric UDAs shown as progress bars, and
 * the field transformations.
 */
class AppearanceState(private val store: Store) {
    private val saved get() = store.appearance

    /** The UDAs shown as bars, with the min and max as typed (so a half-typed number is not lost). */
    val draft = mutableStateMapOf<String, Pair<String, String>>().also { it.putAll(toDraft(saved)) }

    private var nextKey = 0
    private fun toRules(a: Appearance) = a.transformations.map {
        RuleDraft(
            nextKey++, it.match, it.replace, it.fields, it.condition ?: "",
            kind = it.kind ?: "regex", from = it.from ?: "any", to = it.to ?: "", length = it.length?.toString() ?: "",
            prefix = it.prefix ?: "", suffix = it.suffix ?: "",
        )
    }

    /** The transformations, in the order they run. */
    val rules = mutableStateListOf<RuleDraft>().also { it.addAll(toRules(saved)) }

    /** A task with no ID shows its short uuid rather than `-`. */
    var idFallback by mutableStateOf(saved.idFallback)
    var cardIcons by mutableStateOf(saved.cardIcons)

    /** The icon chosen for each UDA (Appearance's `udaIcons`). */
    val udaIcons = mutableStateMapOf<String, String>().also { it.putAll(saved.udaIcons) }

    /** Every UDA the taskrc defines, and any with an icon saved that is not defined (any more), so it can be taken off. */
    val allUdas: List<String>
        get() = ((store.config?.config?.udas?.values?.map { it.name } ?: emptyList()) + udaIcons.keys).distinct()

    var busy by mutableStateOf(false)
    var error by mutableStateOf<String?>(null)
    var done by mutableStateOf(false)

    private var base = saved

    private fun toDraft(a: Appearance) = a.progress.mapValues { (_, p) -> numberText(p.min) to numberText(p.max) }

    /** The numeric UDAs the taskrc defines, and any saved as bars that are not defined (any more), so they can be turned off. */
    val names: List<String>
        get() = (store.config?.config?.udas?.values?.filter { it.type == "numeric" }?.map { it.name } ?: emptyList()).let { defined ->
            (defined + draft.keys).distinct()
        }

    fun range(name: String): Progress? {
        val (min, max) = draft[name] ?: return null
        return Progress(min.trim().toDoubleOrNull() ?: Double.NaN, max.trim().toDoubleOrNull() ?: Double.NaN)
    }

    fun problem(name: String): String? {
        val (min, max) = draft[name] ?: return null
        if (min.isBlank() || max.isBlank()) return "min and max are needed"
        return range(name)?.problem()
    }

    /** The string UDAs the taskrc defines: the fields a transformation may name besides the description and the notes. */
    val stringUdas: List<String>
        get() = store.config?.config?.udas?.values?.filter { it.type == "string" }?.map { it.name } ?: emptyList()

    /** The fields to offer a rule: the text fields, and any it names that are not (any more), so they can be taken off. */
    fun fieldsOf(r: RuleDraft): List<String> = (listOf("description", "annotations") + stringUdas + r.fields).distinct()

    private val current
        get() = Appearance(
            draft.keys.mapNotNull { n -> range(n)?.let { n to it } }.toMap(),
            rules.map { it.rule() },
            idFallback,
            cardIcons,
            udaIcons.filterValues { it.isNotEmpty() }.toMap(),
        )

    /** What the engine says is wrong with the rules (a pattern that does not compile, no fields, a field that is not text). */
    val ruleProblems get() = transformProblems(current.transformations, stringUdas)

    /** What the engine says is wrong with rule [i], without the `transformation 2: ` it starts with. */
    fun problemsOf(i: Int, all: List<String>) = all.filter { it.startsWith("transformation ${i + 1}: ") }.map { it.substringAfter(": ") }
    val invalid get() = draft.keys.any { problem(it) != null } || ruleProblems.isNotEmpty()
    val edited get() = current != saved

    /** Saved somewhere else (the console, a sync): follow it, unless there are edits here. */
    fun follow() {
        val now = saved
        if (now == base) return
        val untouched = current == base
        base = now
        if (untouched) {
            draft.clear()
            draft.putAll(toDraft(now))
            rules.clear()
            rules.addAll(toRules(now))
            idFallback = now.idFallback
            cardIcons = now.cardIcons
            udaIcons.clear()
            udaIcons.putAll(now.udaIcons)
        }
    }

    fun addRule() {
        done = false
        rules += RuleDraft(nextKey++, "", "", listOf("description"))
    }

    fun moveRule(i: Int, by: Int) {
        done = false
        rules.add(i + by, rules.removeAt(i))
    }

    fun edit(i: Int, change: (RuleDraft) -> RuleDraft) {
        done = false
        rules[i] = change(rules[i])
    }

    fun pickField(i: Int, field: String, on: Boolean) = edit(i) { r -> r.copy(fields = if (on) r.fields + field else r.fields - field) }

    fun toggle(name: String, on: Boolean) {
        done = false
        if (on) draft[name] = numberText(DEFAULT_PROGRESS.min) to numberText(DEFAULT_PROGRESS.max) else draft.remove(name)
    }

    suspend fun apply() {
        busy = true
        error = null
        done = false
        try {
            store.saveAppearance(current)
            base = saved
            done = true
        } catch (e: Exception) {
            error = e.message ?: e.toString()
        } finally {
            busy = false
        }
    }
}

/** A number as it is typed: `100`, not `100.0`. */
fun numberText(d: Double): String = if (d == kotlin.math.floor(d) && kotlin.math.abs(d) < 1e15) d.toLong().toString() else d.toString()

/** A part of the page: a rule above its heading, so where one part ends and the next starts is plain. */
@Composable
private fun PartHeading(title: String) {
    HorizontalDivider(Modifier.padding(top = 16.dp, bottom = 8.dp))
    Text(title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AppearancePanel(store: Store, state: AppearanceState) {
    state.follow()
    val scope = rememberCoroutineScope()
    val colors = MaterialTheme.colorScheme
    Column(Modifier.padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        TaskColours(store)

        PartHeading("Cards")
        Row(
            Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable { state.cardIcons = !state.cardIcons; state.done = false },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(state.cardIcons, onCheckedChange = null, modifier = Modifier.padding(horizontal = 8.dp))
            Text("Icons in cards", fontSize = 15.sp)
        }
        Dim("A card (a report's, a kanban's) shows Taskwarrior's fields by an icon, not their report label, and a UDA as a pill of its label and value.")
        if (state.cardIcons) {
            Dim("A UDA shows the icon chosen for it here, and one with none shows its label. The terminal app draws the same icon in its Nerd Font, or as a symbol.")
            for (name in state.allUdas) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    IconPicker(state.udaIcons[name].orEmpty(), { state.udaIcons[name] = it; state.done = false }, "Icon for $name", only = UDA_ICON_SET)
                    Text(name, fontFamily = FontFamily.Monospace, fontSize = 14.sp)
                    if (state.udaIcons[name].isNullOrEmpty()) Dim("its label", size = 12)
                }
            }
        }

        PartHeading("IDs")
        Row(
            Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable { state.idFallback = !state.idFallback; state.done = false },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(state.idFallback, onCheckedChange = null, modifier = Modifier.padding(horizontal = 8.dp))
            Text("Fall back to UUID.short when ID is missing (e.g. completed or deleted)", fontSize = 15.sp)
        }
        Dim("Off, a task with no ID shows - in the ID column, as task all does. Either way, copying the cell gives the whole uuid.")

        PartHeading("Progress bars")
        Dim(
            "A numeric UDA shown as a bar in reports: empty at its minimum, full at its maximum. A value outside the range fills or " +
                "empties the bar; a task with no value shows nothing. It is kept in this app's own settings.json, not in your taskrc.",
        )
        store.appSettings?.appearanceErrors?.takeIf { it.isNotEmpty() }?.let { Text(it.joinToString(" "), color = colors.error, fontSize = 13.sp) }
        if (state.names.isEmpty()) Dim("No numeric UDAs yet. Define one in the taskrc (uda.progress.type=numeric).")
        for (name in state.names) {
            val on = name in state.draft
            Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable { state.toggle(name, !on) }, verticalAlignment = Alignment.CenterVertically) {
                Checkbox(on, onCheckedChange = null, modifier = Modifier.padding(horizontal = 8.dp))
                Text(name, fontSize = 15.sp, fontFamily = FontFamily.Monospace, fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal)
            }
            if (on) {
                val (min, max) = state.draft.getValue(name)
                Row(Modifier.padding(start = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for ((label, value, set) in listOf(
                        Triple("min", min) { v: String -> state.draft[name] = v to max },
                        Triple("max", max) { v: String -> state.draft[name] = min to v },
                    )) {
                        OutlinedTextField(
                            value, { set(it); state.done = false }, Modifier.weight(1f), singleLine = true, label = { Text(label) },
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                        )
                    }
                }
                state.problem(name)?.let { Text(it, Modifier.padding(start = 16.dp), color = colors.error, fontSize = 13.sp) }
            }
        }

        PartHeading("Transformations")
        Dim(
            "Change how a text field is shown before it is drawn as Markdown: Find and replace turns BOR-23434 into a link (Match is " +
                "a regular expression, Replace may use \$1 or \${name}); Change case writes in_progress as In Progress; Trim spaces, " +
                "Cut short and Add before and after do what they say. Each runs only on the fields ticked, and with a Condition (a " +
                "Taskwarrior filter, such as project:FUL) only on the tasks it matches. They run in order, on what the one before " +
                "left. Only how a field is shown changes: the task, filters and exports keep what you typed.",
        )
        if (state.rules.isEmpty()) Dim("No transformations yet.")
        val problems = state.ruleProblems
        val mono = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace)
        state.rules.forEachIndexed { i, r ->
            val own = state.problemsOf(i, problems)
            OutlinedCard(
                Modifier.fillMaxWidth().padding(top = 6.dp),
                border = BorderStroke(1.dp, if (own.isEmpty()) colors.outlineVariant else colors.error),
            ) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Transformation ${i + 1}", Modifier.weight(1f), fontWeight = FontWeight.SemiBold)
                        IconAction("arrow-up", "Move up", { state.moveRule(i, -1) }, size = 16.dp, enabled = i > 0)
                        IconAction("arrow-down", "Move down", { state.moveRule(i, 1) }, size = 16.dp, enabled = i < state.rules.size - 1)
                        IconAction("x", "Remove transformation ${i + 1}", { state.rules.removeAt(i); state.done = false }, size = 16.dp)
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Dim("Kind  ")
                        Choice(TRANSFORM_KINDS.firstOrNull { it.first == r.kind }?.second ?: r.kind, TRANSFORM_KINDS.map { it.second }) { k ->
                            state.edit(i) { it.copy(kind = TRANSFORM_KINDS[k].first) }
                        }
                    }
                    when (r.kind) {
                        "regex" -> {
                            OutlinedTextField(
                                r.match, { v -> state.edit(i) { it.copy(match = v) } }, Modifier.fillMaxWidth(), singleLine = true,
                                label = { Text("Match") }, placeholder = { Text("\\b(BOR-\\d+)\\b") }, textStyle = mono,
                            )
                            OutlinedTextField(
                                r.replace, { v -> state.edit(i) { it.copy(replace = v) } }, Modifier.fillMaxWidth(), singleLine = true,
                                label = { Text("Replace") }, placeholder = { Text("[\$1](https://jira.example.com/browse/\$1)") }, textStyle = mono,
                            )
                        }
                        "case" -> Row(verticalAlignment = Alignment.CenterVertically) {
                            Dim("From  ")
                            Choice(CASE_FROM.firstOrNull { it.first == r.from }?.second ?: r.from, CASE_FROM.map { it.second }) { k ->
                                state.edit(i) { it.copy(from = CASE_FROM[k].first) }
                            }
                            Dim("   To  ")
                            Choice(CASE_TO.firstOrNull { it.first == r.to }?.second ?: "Choose…", CASE_TO.map { it.second }) { k ->
                                state.edit(i) { it.copy(to = CASE_TO[k].first) }
                            }
                        }
                        "truncate" -> OutlinedTextField(
                            r.length, { v -> state.edit(i) { it.copy(length = v) } }, Modifier.fillMaxWidth(), singleLine = true,
                            label = { Text("Length (characters)") }, placeholder = { Text("40") },
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        )
                        "affix" -> {
                            OutlinedTextField(
                                r.prefix, { v -> state.edit(i) { it.copy(prefix = v) } }, Modifier.fillMaxWidth(), singleLine = true,
                                label = { Text("Before") }, textStyle = mono,
                            )
                            OutlinedTextField(
                                r.suffix, { v -> state.edit(i) { it.copy(suffix = v) } }, Modifier.fillMaxWidth(), singleLine = true,
                                label = { Text("After") }, textStyle = mono,
                            )
                        }
                    }
                    Dim("Fields")
                    FlowRow {
                        for (f in state.fieldsOf(r)) {
                            val on = f in r.fields
                            Row(Modifier.heightIn(min = 40.dp).clickable { state.pickField(i, f, !on) }, verticalAlignment = Alignment.CenterVertically) {
                                Checkbox(on, onCheckedChange = null, modifier = Modifier.padding(horizontal = 8.dp))
                                Text(f, Modifier.padding(end = 8.dp), fontSize = 14.sp, fontFamily = FontFamily.Monospace)
                            }
                        }
                    }
                    OutlinedTextField(
                        r.condition, { v -> state.edit(i) { it.copy(condition = v) } }, Modifier.fillMaxWidth(), singleLine = true,
                        label = { Text("Condition") }, placeholder = { Text("a filter, such as project:FUL (empty: every task)") }, textStyle = mono,
                    )
                    own.forEach { Text(it, color = colors.error, fontSize = 13.sp) }
                }
            }
        }
        store.conditionErrors.forEach { Text(it, color = colors.error, fontSize = 13.sp) }
        OutlinedButton(onClick = state::addRule, modifier = Modifier.padding(bottom = 10.dp)) { LucideIcon("plus", size = 14.dp); Text("  Add a transformation") }

        state.error?.let { Text(it, color = colors.error, fontSize = 13.sp) }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            Button({ scope.launch { state.apply() } }, enabled = !state.busy && state.edited && !state.invalid) { Text("Apply") }
            if (state.done) Dim("Saved")
        }
    }
}
