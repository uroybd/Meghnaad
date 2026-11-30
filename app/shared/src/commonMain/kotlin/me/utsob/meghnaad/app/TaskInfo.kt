package me.utsob.meghnaad.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement

@Composable
private fun Field(label: String, content: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(vertical = 5.dp), verticalAlignment = Alignment.Top) {
        Dim(label, Modifier.width(104.dp).padding(top = 1.dp))
        Column(Modifier.weight(1f)) { content() }
    }
}

@Composable
private fun Heading(text: String, icon: String? = null) {
    Row(Modifier.padding(top = 18.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (icon != null) LucideIcon(icon, size = 14.dp)
        Text(text, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
    }
}

@Composable
private fun UrgencyText(u: Double) {
    val x = extras
    val c = when (urgencyLevel(u)) {
        UrgencyLevel.Crit -> MaterialTheme.colorScheme.error
        UrgencyLevel.High -> x.warn
        UrgencyLevel.Mid -> MaterialTheme.colorScheme.onSurface
        UrgencyLevel.Low -> x.dim
    }
    Text(fixed(u, 2), color = c, fontFamily = FontFamily.Monospace, fontSize = 14.sp, fontWeight = if (urgencyLevel(u) >= UrgencyLevel.High) FontWeight.SemiBold else FontWeight.Normal)
}

/** The terms of the urgency, a row each (label, measure × coefficient = what it adds), then the total. */
@Composable
private fun UrgencyTerms(b: UrgencyBreakdown) {
    val mono = FontFamily.Monospace
    Column(Modifier.padding(top = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        b.terms.forEach { t ->
            Row(Modifier.fillMaxWidth()) {
                Text(t[0], fontSize = 12.sp, modifier = Modifier.weight(1f))
                Dim("${t[1]} × ${t[2]} =", size = 12)
                Text(t[3], fontSize = 12.sp, fontFamily = mono, modifier = Modifier.width(52.dp).padding(start = 6.dp))
            }
        }
        HorizontalDivider()
        Row(Modifier.fillMaxWidth()) {
            Text("urgency", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
            Text(b.total, fontSize = 12.sp, fontFamily = mono, fontWeight = FontWeight.SemiBold, modifier = Modifier.width(52.dp).padding(start = 6.dp))
        }
    }
}

/** Everything about one task: its state, dates, tracked time, links to other tasks, UDAs, notes and history (TaskInfo.svelte). */
@Composable
fun TaskInfo(store: Store, task: Row, onOpen: (String) -> Unit) {
    val settings = store.config?.config?.settings
    val infoFmt = formatFor(FormatKind.Info, settings)
    val noteFmt = formatFor(FormatKind.InfoNote, settings)
    val defs = store.config?.config?.udas ?: emptyMap()
    val clipboard = LocalClipboardManager.current
    fun at(epoch: Long) = formatMoment(epoch, store.offsetAt(epoch), infoFmt)
    // History moments carry seconds (a row is the changes within one second); `dateformat.info` (else its default) is used.
    fun stamp(epoch: Long) = if (infoFmt != null) formatMoment(epoch, store.offsetAt(epoch), infoFmt) else formatStamp(epoch, store.offsetAt(epoch))
    val waiting = task.status == "pending" && task.waiting
    val udaKeys = task.extra.keys.filter { it in defs }.sorted()
    val dates = listOf("Entered" to task.entry, "Due" to task.due, "Scheduled" to task.scheduled, "Wait" to task.wait, "Until" to task.until, "Started" to task.start, "Ended" to task.end, "Modified" to task.modified)
    // The journal's "Started task"/"Stopped task" notes are bookkeeping; the sessions table shows them.
    val notes = visibleNotes(task.annotations, store.config?.journal)
    // A string UDA and a note may hold Markdown: its tree, or null for text that is only words.
    val stringUdas = udaKeys.filter { defs.getValue(it).type == "string" }
    val rules = store.rules
    val udaTrees = remember(task.uuid, task.modified, rules) {
        stringUdas.zip(markdownTrees(stringUdas.map { task.extra.getValue(it) }, stringUdas, rules, stringUdas.map { task.uuid })).toMap()
    }
    // A UDA's choice is a pill, showing its value as the transformations have it.
    val pills = remember(task.uuid, task.modified, rules) {
        val names = udaKeys.filter { choiceOf(defs.getValue(it).values, task.extra.getValue(it)) != null }
        names.zip(pillTexts(names.map { task.extra.getValue(it) }, names, rules, names.map { task.uuid })).toMap()
    }
    val noteTrees = remember(task.uuid, task.modified, rules) {
        markdownTrees(notes.map { it.text }, notes.map { "annotations" }, rules, notes.map { task.uuid })
    }
    // The sessions, from the journal's notes by the engine's own helper (as the web and the terminal app read them).
    val log = timeLog(task.annotations, task.start, store.config?.journal, store.clockNow())
    val totalTracked = task.activeSeconds ?: log.total

    Column(Modifier.fillMaxWidth()) {
        Field("ID") {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(task.id?.toString() ?: "–", fontWeight = if (task.id != null) FontWeight.SemiBold else FontWeight.Normal, fontSize = 14.sp)
                Text(
                    shortUuid(task.uuid),
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.androidxClickable { clipboard.setText(AnnotatedString(task.uuid)); store.notify("uuid copied") },
                )
            }
        }
        Field("Status") {
            Chips {
                if (waiting) StatusPill("waiting") else StatusPill(task.status)
                if (task.blocked) StatusPill("blocked")
                if (task.blocking) StatusPill("blocking")
            }
        }
        task.recur?.let { recur ->
            Field("Repeats") {
                Chips {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        LucideIcon("repeat", size = 12.dp)
                        Text(describeRecur(recur), fontSize = 14.sp)
                    }
                    if (task.status == "recurring") Pill("template")
                    task.parent?.let { DepLink(store, it, onOpen) }
                }
            }
        }
        task.iter?.let { iter ->
            Field("Iter") {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    LucideIcon("repeat", size = 12.dp)
                    Text(iter, fontSize = 14.sp)
                }
            }
        }
        task.iterType?.let { Field("Iter type") { Text(it, fontSize = 14.sp) } }
        task.iterCount?.let { Field("Iter count") { Text(it, fontSize = 14.sp) } }
        task.project?.let { p -> Field("Project") { ProjectPath(projectSegments(p), onPick = { store.showProject(it) }) } }
        task.priority?.let { Field("Priority") { Text(it, fontSize = 14.sp, fontWeight = FontWeight.SemiBold) } }
        if (task.tags.isNotEmpty()) Field("Tags") { Chips { task.tags.forEach { t -> Pill(t, onClick = { store.showTag(t) }) } } }
        for ((label, ts) in dates) {
            if (ts != null) Field(label) {
                val overdue = label == "Due" && "OVERDUE" in task.virtualTags
                Text(at(ts), fontSize = 14.sp, color = if (overdue) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface, fontWeight = if (overdue) FontWeight.SemiBold else FontWeight.Normal)
            }
        }
        task.activeSeconds?.let { secs ->
            Field("Time tracked") {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(formatSeconds(secs), fontSize = 14.sp)
                    if (task.start != null) Pill("running", background = extras.ok.copy(alpha = 0.15f), color = extras.ok)
                }
            }
        }
        if (task.depends.isNotEmpty()) Field("Depends on") { Column { task.depends.forEach { d -> DepItem(store, d, asCard = true, onOpen = onOpen) } } }
        if (task.blocking) {
            var blockers by remember(task.uuid, store.rev) { mutableStateOf<List<Row>?>(null) }
            var asking by remember(task.uuid, store.rev) { mutableStateOf(false) }
            var failure by remember(task.uuid, store.rev) { mutableStateOf<String?>(null) }
            // The tasks waiting on this one are looked for when asked, not with every task shown.
            LaunchedEffect(asking) {
                if (!asking) return@LaunchedEffect
                try {
                    val r = store.query(listOf("(", "status:pending", "or", "status:waiting", ")", "depends.has:${task.uuid}", "all"))
                    if (r is CliResult.Report) blockers = r.value.rows else failure = "The tasks could not be read."
                } catch (e: Exception) {
                    failure = e.message ?: e.toString()
                }
                asking = false
            }
            Field("Blocking") {
                val list = blockers
                if (list == null) {
                    TextButton(onClick = { asking = true }, enabled = !asking, contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp)) {
                        Text(if (asking) "Loading…" else "Show the tasks waiting on this", fontSize = 13.sp)
                    }
                    failure?.let { Text(it, color = MaterialTheme.colorScheme.error, fontSize = 13.sp) }
                } else if (list.isEmpty()) {
                    Dim("Nothing is waiting on it now.")
                } else {
                    list.forEach { b -> DepItem(store, b.uuid, row = b, onOpen = onOpen) }
                }
            }
        }
        for (k in udaKeys) Field(udaLabel(defs.getValue(k))) {
            val tree = udaTrees[k]
            val choice = choiceOf(defs.getValue(k).values, task.extra.getValue(k))
            if (choice != null) {
                ChoicePill(store, k, task.extra.getValue(k), choice, pills[k])
            } else if (tree != null) {
                MarkdownView(tree, onToggle = { line -> store.go { tickBox(null, task.uuid, k, task.extra.getValue(k), line) } })
            } else {
                val v = task.extra.getValue(k)
                Text(if (defs.getValue(k).type == "numeric") trimNumber(v) else v, fontSize = 14.sp)
            }
        }
        Field("Urgency") {
            // How it adds up, as `task info` shows it: asked of the engine when it is opened.
            var open by remember(task.uuid) { mutableStateOf(false) }
            Row(
                Modifier.androidxClickable { open = !open },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                UrgencyText(task.urgency)
                LucideIcon(if (open) "chevron-up" else "chevron-down", size = 14.dp)
            }
            if (open) {
                val breakdown = remember(task) {
                    val now = store.clockNow()
                    runCatching { urgencyBreakdown(task, store.config?.config, now, store.offsetAt(now)) }.getOrNull()
                }
                if (breakdown != null) UrgencyTerms(breakdown)
            }
        }
        if (task.virtualTags.isNotEmpty()) Field("Virtual tags") { Dim(task.virtualTags.joinToString(" "), size = 13) }

        // A recurring template lists its instances (newest first).
        if (task.status == "recurring") {
            var instances by remember(task.uuid) { mutableStateOf<List<Row>>(emptyList()) }
            LaunchedEffect(task.uuid, task.mask) {
                instances = try {
                    (store.query(listOf("parent:${task.uuid}", "all")) as? CliResult.Report)?.value?.rows ?: emptyList()
                } catch (e: Exception) {
                    emptyList()
                }
            }
            val shown = instances.sortedByDescending { it.due ?: 0 }.take(10)
            if (shown.isNotEmpty()) {
                Heading("Instances", "repeat")
                for (i in shown) {
                    Row(Modifier.padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            i.due?.let { at(it) } ?: "no due date",
                            fontSize = 14.sp,
                            color = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.androidxClickable { onOpen(i.uuid) }.padding(vertical = 6.dp),
                        )
                        Pill(i.status)
                    }
                }
                if (instances.size > shown.size) Dim("+${instances.size - shown.size} older")
            }
        }

        if (log.sessions.isNotEmpty()) {
            Heading("Time sessions", "timer")
            // A phone's width: the start and the stop one above the other in one column, the duration at the end.
            Column(Modifier.fillMaxWidth()) {
                Row(Modifier.fillMaxWidth()) {
                    Dim("#", Modifier.width(26.dp), 12)
                    Dim("Started → stopped", Modifier.weight(1f), 12)
                    Dim("Duration", size = 12)
                }
                log.sessions.forEachIndexed { i, s ->
                    Row(Modifier.fillMaxWidth().padding(vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                        Dim("${i + 1}", Modifier.width(26.dp), 12)
                        Column(Modifier.weight(1f)) {
                            Text(stamp(s.start), fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                            if (s.end != null) {
                                Text("→ ${stamp(s.end)}", fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                            } else {
                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    Text("→", fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                                    Pill("running", background = extras.ok.copy(alpha = 0.15f), color = extras.ok)
                                }
                            }
                            // The notes written during it, a line each.
                            if (s.description.isNotEmpty()) Dim(s.description, size = 12)
                        }
                        Text(formatSeconds(s.seconds), fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                    }
                }
                HorizontalDivider(Modifier.padding(vertical = 4.dp))
                Row(Modifier.fillMaxWidth()) {
                    Text("Total", Modifier.weight(1f), fontSize = 12.sp)
                    Text(formatSeconds(totalTracked), fontFamily = FontFamily.Monospace, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                }
            }
        }

        if (notes.isNotEmpty()) {
            Heading("Annotations")
            notes.forEachIndexed { i, a ->
                Row(Modifier.padding(vertical = 3.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Dim(formatMoment(a.entry, store.offsetAt(a.entry), noteFmt), size = 12)
                    val tree = noteTrees.getOrNull(i)
                    if (tree != null) MarkdownView(tree, Modifier.weight(1f)) else Text(a.text, fontSize = 14.sp)
                }
            }
        }

        // Closed until asked for, and fetched then (`_history`): the log grows with every edit, and is rarely what you opened the task for.
        var histOpen by remember(task.uuid) { mutableStateOf(false) }
        var history by remember(task.uuid) { mutableStateOf<List<HistoryEntry>?>(null) }
        var histError by remember(task.uuid) { mutableStateOf<String?>(null) }
        LaunchedEffect(task.uuid, task.modified, histOpen) {
            if (!histOpen) return@LaunchedEffect
            histError = null
            try {
                when (val r = store.query(listOf("_history", task.uuid))) {
                    is CliResult.Json -> history = engineJson.decodeFromJsonElement(ListSerializer(HistoryEntry.serializer()), r.value as JsonElement)
                    else -> histError = "The history could not be read."
                }
            } catch (e: Exception) {
                histError = e.message ?: e.toString()
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(top = 14.dp).androidxClickable { histOpen = !histOpen }.padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            LucideIcon(if (histOpen) "chevron-down" else "chevron-right", size = 14.dp)
            Text("History", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
            history?.let { Dim("· ${it.size} ${if (it.size == 1) "moment" else "moments"}") }
        }
        if (histOpen) {
            val h = history
            when {
                histError != null -> Text(histError!!, color = MaterialTheme.colorScheme.error, fontSize = 13.sp)
                h == null -> Dim("Loading…")
                h.isEmpty() -> Dim("Nothing is recorded: journal.info is off, or the changes came before this app last started.")
                else -> for (e in h) {
                    Column(Modifier.padding(vertical = 4.dp)) {
                        Text(stamp(e.at), fontFamily = FontFamily.Monospace, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        for (c in e.changes) Text(describeChange(c, ::stamp), fontSize = 13.sp)
                    }
                }
            }
        }

        if (task.orphans.isNotEmpty()) {
            Row(Modifier.padding(top = 18.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                LucideIcon("lock", size = 14.dp)
                Text("Not defined in your taskrc", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                Pill("read-only")
            }
            for (k in task.orphans) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(k, fontFamily = FontFamily.Monospace, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(task.extra[k] ?: "", fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                }
            }
        }
    }
}


private fun Modifier.androidxClickable(onClick: () -> Unit): Modifier = this.clickable(onClick = onClick)
