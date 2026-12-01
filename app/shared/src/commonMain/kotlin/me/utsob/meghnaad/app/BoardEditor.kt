package me.utsob.meghnaad.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.launch

// Changing a board on the phone (BoardsPage.svelte's edit mode, SectionForm.svelte, ColorPicker.svelte). The board is drawn as it will
// look (BoardGrid.kt): a tap picks a card, its corner resizes it and the bar above moves it earlier or later; its settings are in a
// pop-up, as the web has them in a panel at the side. Everything else is the web's: the name, description,
// filter and address of the board, and for each section its title, type, filter, measure, grouping, order, series, colours and, for a
// burndown, the state a series counts. The engine says whether the draft is valid (BoardsEdit.kt).

@Composable
private fun TextBox(label: String, value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier, mono: Boolean = false, error: String? = null, prefix: String? = null, number: Boolean = false, placeholder: String? = null, enabled: Boolean = true) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth(),
        enabled = enabled,
        label = { Text(label, fontSize = 12.sp) },
        placeholder = placeholder?.let { { Text(it, fontSize = 13.sp) } },
        prefix = prefix?.let { { Text(it, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant) } },
        textStyle = MaterialTheme.typography.bodyMedium.let { if (mono) it.copy(fontFamily = FontFamily.Monospace) else it },
        isError = error != null,
        supportingText = error?.let { { Text(it, fontSize = 11.sp) } },
        singleLine = true,
        keyboardOptions = if (number) KeyboardOptions(keyboardType = KeyboardType.Number) else KeyboardOptions.Default,
    )
}

/**
 * The controls a board offers (ControlsEditor.svelte): each a name (what a filter writes after `$`), an optional label (any text), its
 * settings by kind, and the value it starts with. What the engine thinks of them (a name used twice, a date it cannot read) is said with
 * the board's other problems.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun BoardControlsEditor(store: Store, controls: List<Control>, onChange: (List<Control>) -> Unit) {
    val sources = listOf("project" to "Projects", "tags" to "Tags") +
        store.udas.filter { it.values.isNotEmpty() }.map { it.name to (it.label ?: it.name) }
    Labeled("Controls") {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            controls.forEachIndexed { i, c ->
                fun set(now: Control) = onChange(controls.mapIndexed { j, x -> if (j == i) now else x })
                val called = c.name.ifEmpty { "control ${i + 1}" }
                Column(
                    Modifier.fillMaxWidth().border(BorderStroke(1.dp, MaterialTheme.colorScheme.outline), RoundedCornerShape(8.dp)).padding(8.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(CONTROL_TYPES.firstOrNull { it.first == c.type }?.second ?: c.type, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    TextBox("Name of control ${i + 1}", c.name, { set(c.copy(name = it.trim().lowercase())) }, mono = true)
                    TextBox("Label", c.label.orEmpty(), { set(c.copy(label = it.ifEmpty { null })) }, placeholder = rangeLabel(c.name))
                    if (c.type == "select") {
                        Pick("From", sources.map { it.first to it.second }, c.source) { set(c.copy(source = it, values = null)) }
                        Row(Modifier.clickable { set(c.copy(multiple = if (c.multiple == true) null else true, values = if (c.multiple == true) c.values?.take(1) else c.values)) }, verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(c.multiple == true, onCheckedChange = null)
                            Text("Several at once", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
                        }
                        if (c.multiple == true) {
                            TextBox("What joins the values of $called", c.join.orEmpty(), { set(c.copy(join = it.ifEmpty { null })) }, mono = true, placeholder = "or")
                        }
                        Row(Modifier.clickable { set(c.copy(completed = if (c.completed == true) null else true)) }, verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(c.completed == true, onCheckedChange = null)
                            Text("Offer values of completed tasks", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
                        }
                        Row(Modifier.clickable { set(c.copy(typed = if (c.typed == true) null else true)) }, verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(c.typed == true, onCheckedChange = null)
                            Text("Typed in at first", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
                        }
                    }
                    if (c.type == "boolean") {
                        TextBox("Filter of $called when on", c.on.orEmpty(), { set(c.copy(on = it)) }, mono = true, placeholder = "+next")
                        TextBox("Filter of $called when off", c.off.orEmpty(), { set(c.copy(off = it)) }, mono = true, placeholder = "nothing")
                    }
                    Labeled("Starts as") { ControlField(store, c, ::set) }
                    Dim("Use it in a filter as ${usage(c)}.", size = 11)
                    TextButton({ onChange(controls.filterIndexed { j, _ -> j != i }) }) { Text("Remove $called", fontSize = 12.sp, color = MaterialTheme.colorScheme.error) }
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                CONTROL_TYPES.forEach { (type, label) ->
                    OutlinedButton({
                        val base = type
                        val taken = controls.map { it.name }.toSet()
                        val name = generateSequence(1) { it + 1 }.map { if (it == 1) base else "$base$it" }.first { it !in taken }
                        onChange(controls + newControl(type, name))
                    }, contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 4.dp)) { Text("+ $label", fontSize = 12.sp) }
                }
            }
            Dim(
                "Any filter on the board can use a control: due.after:\$daterange.start, urgency.above:\$number, project:\$select (what is chosen, " +
                    "the term written for each value and joined: ( project:A or project:B ); an or is put in parentheses, any other join such as | " +
                    "joins the values in the one term), \$boolean (its text for on or off). A selection can also be typed as an expression, " +
                    "a and (b or c), and \$select.asNative is short for the term its source writes (project:\$select, +\$tags). A selection with nothing chosen, or an empty text, picks every task.",
                size = 11,
            )
        }
    }
}

/** Groups of a chart written with commas between them (SectionForm.svelte), kept when the field is left or done; none is null. */
@Composable
private fun GroupsBox(label: String, groups: List<String>?, placeholder: String, onChange: (List<String>?) -> Unit) {
    val saved = groups.orEmpty().joinToString(", ")
    var text by remember(saved) { mutableStateOf(saved) }
    fun keep() {
        val got = text.split(',').map { it.trim() }.filter { it.isNotEmpty() }.distinct()
        if (got != groups.orEmpty()) onChange(got.ifEmpty { null })
    }
    OutlinedTextField(
        value = text,
        onValueChange = { text = it },
        modifier = Modifier.fillMaxWidth().onFocusChanged { if (!it.isFocused) keep() },
        label = { Text(label, fontSize = 12.sp) },
        placeholder = { Text(placeholder, fontSize = 13.sp) },
        textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { keep() }),
    )
}

/** A field with a label above it, for the dropdowns. */
@Composable
private fun Labeled(label: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Dim(label, size = 12)
        content()
    }
}

/** A dropdown of labelled values. */
@Composable
private fun Pick(label: String, options: List<Pair<String?, String>>, selected: String?, onPick: (String?) -> Unit) {
    Labeled(label) {
        Choice(options.firstOrNull { it.first == selected }?.second ?: selected.orEmpty(), options.map { it.second }) { onPick(options[it].first) }
    }
}

/** Suggestions for a field: tap one to use it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Suggestions(names: List<String>, onPick: (String) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        names.forEach { n ->
            Box(Modifier.clip(RoundedCornerShape(4.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).clickable { onPick(n) }.padding(horizontal = 8.dp, vertical = 4.dp)) {
                Text(n, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** Edit a board: the board as it will look, a card picked by a tap, its settings in a pop-up, and Save. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun BoardEditScreen(store: Store, editor: BoardEditor, onDone: () -> Unit) {
    val scope = rememberCoroutineScope()
    val colors = MaterialTheme.colorScheme
    val d = editor.draft
    var confirmDelete by remember { mutableStateOf(false) }
    // A board with nothing in it starts with its settings in view; one with cards, with the cards.
    var showSettings by remember { mutableStateOf(d.sections.isEmpty()) }
    val data = rememberBoardData(store, d, wait = true)
    val picked = d.sections.firstOrNull { it.id == editor.selected }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.padding(start = 12.dp, end = 12.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Editing ${d.name}", Modifier.weight(1f), fontSize = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            TextButton(onDone, enabled = !editor.busy) { Text("Cancel") }
            Button({ scope.launch { if (editor.save()) onDone() } }, enabled = editor.valid && !editor.busy) { Text("Save") }
        }

        // What the picked card can do stays in reach while the board scrolls.
        Surface(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), shape = RoundedCornerShape(12.dp), color = colors.surfaceContainerHigh) {
            Row(Modifier.padding(start = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                if (picked == null) {
                    Dim("Tap a card to pick it. Drag its corner to resize it.", Modifier.weight(1f).padding(vertical = 10.dp), size = 13)
                } else {
                    Text(picked.title.ifEmpty { "(no title)" }, Modifier.weight(1f), fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    IconAction("arrow-up", "Move ${picked.title} earlier", { editor.move(picked.id, -1) }, size = 18.dp, box = 44.dp)
                    IconAction("arrow-down", "Move ${picked.title} later", { editor.move(picked.id, 1) }, size = 18.dp, box = 44.dp)
                    IconAction("pencil", "Settings of ${picked.title}", { editor.opened = picked.id }, size = 18.dp, box = 44.dp)
                    IconAction("copy", "Duplicate ${picked.title}", { editor.duplicate(picked.id) }, size = 18.dp, box = 44.dp)
                    IconAction("trash-2", "Remove ${picked.title}", { editor.remove(picked.id) }, size = 18.dp, box = 44.dp, tint = colors.error)
                }
            }
        }

        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(horizontal = 12.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(Modifier.fillMaxWidth().clickable { showSettings = !showSettings }, verticalAlignment = Alignment.CenterVertically) {
                        Text("Board settings", Modifier.weight(1f).padding(vertical = 10.dp), fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                        LucideIcon(if (showSettings) "chevron-up" else "chevron-down", size = 18.dp)
                    }
                    if (showSettings) {
                        TextBox("Name", d.name, { v -> editor.edit { it.copy(name = v) } })
                        TextBox("Description", d.description.orEmpty(), { v -> editor.edit { it.copy(description = v.ifEmpty { null }) } }, placeholder = "optional")
                        TextBox(
                            "Address", d.id, { v -> editor.edit { it.copy(id = v.trim().lowercase()) } },
                            mono = true, prefix = "/board/",
                            error = editor.slugError,
                        )
                        if (editor.slugError == null) Dim("The last part of the board's link, so it can be shared: meghnaad://board/${d.id}", size = 11)
                        Labeled("Filter for every section") {
                            CompletingField(d.filter.orEmpty(), { v -> editor.edit { it.copy(filter = v.ifEmpty { null }) } }, store.vocab, placeholder = "optional: project:Home")
                        }
                        BoardControlsEditor(store, d.controls) { controls -> editor.edit { it.copy(controls = controls) } }
                        Spacer4()
                    }
                }
            }

            Dim("Add a card")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                SECTION_TYPES.forEach { t -> OutlinedButton({ editor.add(t.id) }, contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 4.dp)) { Text("+ ${t.label}", fontSize = 12.sp) } }
            }

            if (d.sections.isEmpty()) Dim("Nothing here yet. Add a card.")
            BoardGrid(
                store, d.sections, data, onInfo = {},
                edit = GridEdit(editor.selected, { editor.selected = it }, { editor.layout(it) }),
            )

            val problems = editor.check.errors
            if (problems.isNotEmpty()) problems.forEach { Text("• $it", color = colors.error, fontSize = 12.sp) }
            editor.error?.let { Text(it, color = colors.error, fontSize = 13.sp) }

            TextButton({ confirmDelete = true }, enabled = !editor.busy) { Text("Delete this board", color = colors.error) }
        }
    }

    // The settings of a card are in a pop-up over the board, not among the cards.
    d.sections.firstOrNull { it.id == editor.opened }?.let { s ->
        SectionDialog(store, s, editor.draft.controls, onChange = { editor.update(it) }, onDismiss = { editor.opened = null })
    }

    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Delete ${d.name}?") },
            text = { Text("The board and its sections are removed from the settings. Your tasks are not touched.") },
            confirmButton = { TextButton({ confirmDelete = false; scope.launch { if (editor.delete()) onDone() } }) { Text("Delete", color = colors.error) } },
            dismissButton = { TextButton({ confirmDelete = false }) { Text("Keep") } },
        )
    }
}

/** The settings of a card in a pop-up that fills the screen, so the form has room and the keyboard does not cover it. */
@Composable
private fun SectionDialog(store: Store, s: Section, controls: List<Control>, onChange: (Section) -> Unit, onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.padding(start = 16.dp, end = 8.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(s.title.ifEmpty { "Card" }, Modifier.weight(1f), fontSize = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    Button(onDismiss) { Text("Done") }
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp)) { SectionForm(store, s, controls, onChange) }
            }
        }
    }
}

/** The settings of one section. */
@Composable
private fun SectionForm(store: Store, s: Section, controls: List<Control>, onChange: (Section) -> Unit) {
    val udas = store.udas
    // The board's date ranges, which a chart's axis, Per and Keep can use.
    val ranges = dateRanges(controls)
    Column(Modifier.padding(end = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextBox("Title", s.title, { onChange(s.copy(title = it)) })
        Pick("Shows", SECTION_TYPES.map { it.id to it.label }, s.type) { onChange(withType(s, it ?: s.type)) }
        Labeled("Filter") {
            CompletingField(s.filter.orEmpty(), { v -> onChange(s.copy(filter = v.ifEmpty { null })) }, store.vocab, placeholder = "Which tasks: project:Home +work")
        }
        Row(Modifier.clickable { onChange(s.copy(ignoreBoardFilter = if (s.ignoreBoardFilter == true) null else true)) }, verticalAlignment = Alignment.CenterVertically) {
            Checkbox(s.ignoreBoardFilter == true, onCheckedChange = null)
            Text("Ignore the board's filter", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
        }

        if (s.type == "table") {
            Pick("Report", store.offeredReports.map { it.name to it.name }, s.report ?: store.defaultReport) { onChange(s.copy(report = it)) }
            return@Column
        }

        Pick("Measure", MEASURES, s.measure.fn) { fn ->
            onChange(s.copy(measure = if (fn == "count" || fn == null) Measure("count") else Measure(fn, s.measure.field ?: measurableFields(udas).first())))
        }
        if (s.measure.fn != "count") {
            TextBox("Field", s.measure.field.orEmpty(), { onChange(s.copy(measure = Measure(s.measure.fn, it.trim()))) })
            Suggestions(measurableFields(udas)) { onChange(s.copy(measure = Measure(s.measure.fn, it))) }
        }

        if (isChartType(s.type)) {
            val dates = dateFields(udas)
            val time = s.by?.time
            val kinds = listOf("field" to "The value of", "time" to "A date, by") + if (s.type != "heatmap") listOf("groups" to "Groups you write") else emptyList()
            val kind = when {
                time != null -> "time"
                s.by?.groups != null -> "groups"
                else -> "field"
            }
            Pick("Group by", kinds, kind) { k ->
                onChange(
                    s.copy(
                        by = when (k) {
                            "time" -> By(time = TimeBy("entry", "week"))
                            "groups" -> By(groups = listOf(WrittenGroup("Group 1")))
                            else -> By(field = "project")
                        },
                    ),
                )
            }
            if (time != null) {
                Pick("Date", dates.map { it to it }, time.field) { onChange(s.copy(by = By(time = time.copy(field = it ?: time.field)))) }
                // The steps, and the largest group of each date range of the board, as it is now.
                val groups = largestGroups(controls, store.boardZone())
                val perGroups = ranges.map { r ->
                    "\$${r.name}.lg_group.name" to "Largest group${if (ranges.size > 1) " of ${controlLabel(r)}" else ""} (currently ${groups[r.name] ?: "not a date range yet"})"
                }
                Pick("Per", STEPS.map { it to it } + perGroups, time.step) { onChange(s.copy(by = By(time = time.copy(step = it ?: time.step)))) }
                // What the axis covers: as far as the tasks go, a date range of the board, or two dates of its own.
                val over = when (val r = time.range) {
                    null -> ""
                    is AxisRange.Named -> "range:${r.name}"
                    is AxisRange.Own -> "own"
                }
                val overs = listOf("" to "As far as the tasks go") + ranges.map { "range:${it.name}" to "${controlLabel(it)} (the board's date range)" } + ("own" to "Dates of its own…")
                Pick("Over", overs, over) { v ->
                    val range = when {
                        v.isNullOrEmpty() -> null
                        v == "own" -> AxisRange.Own("sow", "eow")
                        else -> AxisRange.Named(v.removePrefix("range:"))
                    }
                    onChange(s.copy(by = By(time = time.copy(range = range))))
                }
                (time.range as? AxisRange.Own)?.let { r ->
                    TextBox("From", r.start, { onChange(s.copy(by = By(time = time.copy(range = r.copy(start = it.trim()))))) }, mono = true, placeholder = "sow, 2026-10-01")
                    TextBox("To", r.end, { onChange(s.copy(by = By(time = time.copy(range = r.copy(end = it.trim()))))) }, mono = true, placeholder = "eow, 2026-10-31")
                }
            } else if (s.by?.groups == null) {
                TextBox("Attribute", s.by?.field.orEmpty(), { onChange(s.copy(by = By(field = it.trim()))) })
                Suggestions(groupableFields(udas)) { onChange(s.copy(by = By(field = it))) }
            }
            if (s.type == "heatmap") {
                // The rows: a part of a date that comes round again, or the value of an attribute; none is a row for each series.
                val rows = s.rows
                val kind = when {
                    rows?.time != null -> rows.time.part
                    rows != null -> "field"
                    else -> ""
                }
                val choices = listOf("" to "A row for each series") + ROW_PARTS + ("field" to "The value of")
                Pick("Rows", choices, kind) { v ->
                    val next = when {
                        v.isNullOrEmpty() -> null
                        v == "field" -> Rows(field = "project")
                        else -> Rows(time = PartBy(rows?.time?.field ?: s.by?.time?.field ?: "entry", v))
                    }
                    onChange(s.copy(rows = next))
                }
                if (rows?.time != null) {
                    Pick("Date of the rows", dates.map { it to it }, rows.time.field) { v -> onChange(s.copy(rows = Rows(time = rows.time.copy(field = v ?: rows.time.field)))) }
                } else if (rows != null) {
                    TextBox("Attribute of the rows", rows.field.orEmpty(), { onChange(s.copy(rows = Rows(field = it.trim()))) })
                    Suggestions(groupableFields(udas)) { onChange(s.copy(rows = Rows(field = it))) }
                }
            }
            if (isStackableType(s.type)) {
                // A series of each value of a field, stacked: it takes the place of several series.
                val free = s.series.size <= 1
                TextBox("Stack by", s.stackBy?.field.orEmpty(), { v -> onChange(withStack(s) { it.copy(field = v.trim()) }) }, placeholder = "nothing; or project", enabled = free)
                if (free) Suggestions(groupableFields(udas)) { f -> onChange(withStack(s) { it.copy(field = f) }) }
                if (s.stackBy != null) {
                    GroupsBox("Stack only", s.stackBy.only, "all; or home, work") { v -> onChange(withStack(s) { it.copy(only = v) }) }
                    GroupsBox("Stack leaving out", s.stackBy.except, "none; or (none)") { v -> onChange(withStack(s) { it.copy(except = v) }) }
                }
            }
            Pick("Order", ORDERS, s.sort) { onChange(s.copy(sort = it)) }
            TextBox("Keep", s.limit.orEmpty(), { v -> onChange(s.copy(limit = v.trim().ifEmpty { null })) }, mono = true, placeholder = "all, 12 or \$range.day_count")
            if (s.by != null && s.by.time == null) {
                GroupsBox("Show only", s.only, "all; or feature, bugfix") { onChange(s.copy(only = it)) }
                GroupsBox("Leave out", s.except, "none; or jira, work") { onChange(s.copy(except = it)) }
            }
        }

        if (isChartType(s.type) && s.by?.groups != null) GroupsEditor(store, s, onChange)
        if (hasManySeries(s.type)) SeriesEditor(store, s, onChange)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SeriesEditor(store: Store, s: Section, onChange: (Section) -> Unit) {
    val udas = store.udas
    fun setSeries(list: List<Series>) = onChange(s.copy(series = list))
    fun patch(i: Int, f: (Series) -> Series) = setSeries(s.series.mapIndexed { j, x -> if (j == i) f(x) else x })

    Column(Modifier.fillMaxWidth().border(BorderStroke(1.dp, MaterialTheme.colorScheme.outline), RoundedCornerShape(8.dp)).padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Series", fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        Dim("Each series is its own line or set of bars, of the tasks its filter picks (added to the filters above). With none, the chart is the one measure above. When they are stacked, the first is at the bottom and the next on it: Move changes the order. In a heatmap with rows a series is a colour and a grid of its own, or, stacked, they are added into one; with no rows a series is a row, and stacked they are one row.", size = 11)
        s.series.forEachIndexed { i, x ->
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                TextBox("Name of series ${i + 1}", x.label, { v -> patch(i) { it.copy(label = v) } })
                Labeled("Filter") {
                    CompletingField(x.filter.orEmpty(), { v -> patch(i) { it.copy(filter = v.ifEmpty { null }) } }, store.vocab, placeholder = "outcome:failed")
                }
                if (s.by?.time != null) {
                    Pick("Counts", listOf("period" to "What happened in each period") + SPAN_PRESETS.map { it.id to it.label } + ("custom" to "Open between two dates…"), spanKind(x)) { kind ->
                        patch(i) { it.copy(span = spanFor(kind ?: "period")) }
                    }
                    val span = x.span
                    if (span != null && spanKind(x) == "custom") {
                        val dates = dateFields(udas)
                        Pick("From", dates.map { it to it }, span.from) { v -> patch(i) { it.copy(span = span.copy(from = v ?: span.from)) } }
                        Pick("Until", listOf<Pair<String?, String>>(null to "never") + dates.map { it to it }, span.to) { v -> patch(i) { it.copy(span = span.copy(to = v)) } }
                        Pick("Unless", listOf<Pair<String?, String>>(null to "nothing") + dates.map { it to "$it has passed" }, span.unless) { v -> patch(i) { it.copy(span = span.copy(unless = v)) } }
                    }
                }
                ColorChoice(x.color, i, extras.dark) { c -> patch(i) { it.copy(color = c) } }
                LeaveOut(x.ignoreSectionFilter == true, x.ignoreBoardFilter == true) { section, board ->
                    patch(i) { it.copy(ignoreSectionFilter = section.takeIf { b -> b }, ignoreBoardFilter = board.takeIf { b -> b }) }
                }
                // The order is the order of stacking: the first is at the bottom, the next on it.
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    TextButton({ setSeries(moveSeries(s.series, i, -1)) }, enabled = i > 0) { Text("Move series ${i + 1} up", fontSize = 12.sp) }
                    TextButton({ setSeries(moveSeries(s.series, i, 1)) }, enabled = i < s.series.size - 1) { Text("Move series ${i + 1} down", fontSize = 12.sp) }
                }
                TextButton({ setSeries(s.series.filterIndexed { j, _ -> j != i }) }) { Text("Remove series ${i + 1}", fontSize = 12.sp, color = MaterialTheme.colorScheme.error) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ setSeries(s.series + Series("Series ${s.series.size + 1}")) }, enabled = !seriesFull(s)) { Text("+ Add series", fontSize = 12.sp) }
            if (s.series.size > 1 || s.stacked == true || s.stackBy != null) {
                Row(Modifier.clickable { onChange(withStacked(s, !isStacked(s))) }, verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(isStacked(s), onCheckedChange = null)
                    Text("Stacked", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
                }
            }
        }
    }
}

/** The groups the board writes (SectionForm.svelte), as Chart.js has labels: each a label, a filter, a colour, and what it leaves out. */
@Composable
private fun GroupsEditor(store: Store, s: Section, onChange: (Section) -> Unit) {
    val groups = s.by?.groups.orEmpty()
    fun setGroups(list: List<WrittenGroup>) = onChange(s.copy(by = By(groups = list)))
    fun patch(i: Int, f: (WrittenGroup) -> WrittenGroup) = setGroups(groups.mapIndexed { j, g -> if (j == i) f(g) else g })
    Column(Modifier.fillMaxWidth().border(BorderStroke(1.dp, MaterialTheme.colorScheme.outline), RoundedCornerShape(8.dp)).padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Groups", fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        Dim("Each group is a slice of a pie, a bar or a point: the tasks its filter picks (added to the filters of the board, the chart and each series, unless it leaves them out), in this order.", size = 11)
        groups.forEachIndexed { i, g ->
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                TextBox("Label of group ${i + 1}", g.label, { v -> patch(i) { it.copy(label = v) } })
                Labeled("Filter") {
                    CompletingField(g.filter.orEmpty(), { v -> patch(i) { it.copy(filter = v.ifEmpty { null }) } }, store.vocab, placeholder = "status:completed outcome:success")
                }
                ColorChoice(g.color, i, extras.dark) { c -> patch(i) { it.copy(color = c) } }
                LeaveOut(g.ignoreSectionFilter == true, g.ignoreBoardFilter == true) { section, board ->
                    patch(i) { it.copy(ignoreSectionFilter = section.takeIf { b -> b }, ignoreBoardFilter = board.takeIf { b -> b }) }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    TextButton({ setGroups(moveGroup(groups, i, -1)) }, enabled = i > 0) { Text("Move group ${i + 1} up", fontSize = 12.sp) }
                    TextButton({ setGroups(moveGroup(groups, i, 1)) }, enabled = i < groups.size - 1) { Text("Move group ${i + 1} down", fontSize = 12.sp) }
                }
                if (groups.size > 1) {
                    TextButton({ setGroups(groups.filterIndexed { j, _ -> j != i }) }) { Text("Remove group ${i + 1}", fontSize = 12.sp, color = MaterialTheme.colorScheme.error) }
                }
            }
        }
        OutlinedButton({
            val taken = groups.map { it.label.trim() }.toSet()
            val n = generateSequence(groups.size + 1) { it + 1 }.first { "Group $it" !in taken }
            setGroups(groups + WrittenGroup("Group $n"))
        }, enabled = groups.size < MAX_GROUPS) { Text("+ Add group", fontSize = 12.sp) }
    }
}

/** A series' or a group's two boxes: leave out the chart's filter, and the board's. */
@Composable
private fun LeaveOut(section: Boolean, board: Boolean, onChange: (Boolean, Boolean) -> Unit) {
    Row(Modifier.clickable { onChange(!section, board) }, verticalAlignment = Alignment.CenterVertically) {
        Checkbox(section, onCheckedChange = null)
        Text("Without the chart's filter", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
    }
    Row(Modifier.clickable { onChange(section, !board) }, verticalAlignment = Alignment.CenterVertically) {
        Checkbox(board, onCheckedChange = null)
        Text("Without the board's filter", fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp))
    }
}

/** A series' colour: the default for its place, Taskwarrior's basic colours by name, or any `#rrggbb`. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ColorChoice(value: String?, position: Int, dark: Boolean, onChange: (String?) -> Unit) {
    val primary = MaterialTheme.colorScheme.primary
    var hex by remember(value) { mutableStateOf(if (value?.startsWith("#") == true) value else "") }
    Labeled("Colour") {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            @Composable
            fun Swatch(color: Color, selected: Boolean, label: String, onClick: () -> Unit) {
                Box(
                    Modifier.size(24.dp).background(color, RoundedCornerShape(4.dp))
                        .border(BorderStroke(if (selected) 2.dp else 1.dp, if (selected) primary else MaterialTheme.colorScheme.outline), RoundedCornerShape(4.dp))
                        .clickable(onClick = onClick),
                )
            }
            Swatch(defaultSeriesColor(position, dark), value == null, "Default colour (${defaultSeriesName(position)})") { onChange(null) }
            CHART_COLOR_NAMES.forEach { n -> Swatch(namedColor(n, dark) ?: Color.Gray, value?.trim()?.lowercase() == n, n) { onChange(n) } }
        }
        TextBox(
            "or any colour", hex,
            { v -> hex = v; if (v.isEmpty()) onChange(null) else if (hexColor(v) != null) onChange(v.lowercase()) },
            mono = true, placeholder = "#rrggbb", error = if (hex.isNotEmpty() && hexColor(hex) == null) "a colour is #rgb or #rrggbb" else null,
        )
    }
}
