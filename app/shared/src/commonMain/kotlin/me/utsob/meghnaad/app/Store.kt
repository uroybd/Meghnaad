package me.utsob.meghnaad.app

import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** Where the app is in getting started. */
enum class Setup {
    /** Looking at whether the device is connected to a bucket, or was told to go without. */
    Checking,

    /** Neither: the first screen asks. */
    NeedsConnection,

    /** The engine is starting (and fetching the tasks, the first time). */
    Starting,
    Ready,

    /** The engine could not start: [Store.error] says why. */
    Failed,
}

enum class View { Tasks, Projects, Tags, Summary, Calendar, Burndown, Boards, Kanban, Console, Settings }

enum class SettingsTab { General, Device, Appearance, Keys, Taskrc, Tasksh, Kanban, Commands, Hooks, Urgency, Sync }

/** The pages that show one command's answer with the same component the console uses. */
enum class Panel { Summary, Calendar, Burndown }

/** What is run: a typed command line, or pre-split arguments (no quoting concerns): exactly one of them. */
data class CliInput(val line: String? = null, val args: List<String>? = null)

/** One command and what came of it: a line of the console's scrollback, or the live table of the Tasks view. */
class Entry(val id: Int, input: CliInput, title: String, /** The page it belongs to, which may run it in a context of its own; the console's entries have none. */ val scope: String? = null) {
    var input by mutableStateOf(input)
    /** What was run, as it would be typed. */
    var title by mutableStateOf(title)
    var result by mutableStateOf<CliResult?>(null)
    var loading by mutableStateOf(false)
    /** A transport-level failure (not a command error, which arrives as an `error` result). */
    var failure by mutableStateOf<String?>(null)
    var at by mutableStateOf(0.0)
    /** What the hooks printed while this command ran. */
    var feedback by mutableStateOf<List<HookLine>>(emptyList())
    /** What was already answered on this command, for the questions that follow the first. */
    var answers by mutableStateOf(Answers())
    /** The question it asked was answered no. */
    var declined by mutableStateOf(false)
    /** It continues the line above it (a later statement of `a ; b`): drawn under the same heading. */
    var chained by mutableStateOf(false)
}

/** [busy] is something still going on: it stays until the work says how it went. */
class Toast(val text: String, val bad: Boolean = false, val busy: Boolean = false)

/** What [Store.waitOrRelease] came to: the work's answer, and whether the form had let go of it by then. */
data class Released<T>(val value: T, val released: Boolean)

/** A question put to the person, answered by a dialog: `yes` is what the engine's `confirmation` wants. */
class Ask(val message: String, val yes: String = "Yes", val no: String = "No", val answer: CompletableDeferred<Boolean> = CompletableDeferred())

/** The question of where a phone's tasks go when it is set to sync somewhere they were not synced before: `merge`, `replace` or null (leave it). */
class SwitchAsk(val message: String, val answer: CompletableDeferred<String?> = CompletableDeferred())

class DetailRef(val uuid: String, val from: Entry?)

class EditRef(val row: Row, val from: Entry?)

/**
 * The add-task dialog: [quick] is the one line with a preview of the task (starting with [line]), otherwise the full form,
 * which starts from [seed] when the line was broken down first. [n] makes each ask a new one, so "add another" starts it again.
 */
class AddRef(val n: Int, val quick: Boolean, val line: String = "", val seed: FormSeed? = null)

/** Which rows of the Tasks list are ticked, in the order they were ticked: held here so the list, the bulk bar and the console see the same ones. */
class Selection {
    val uuids = mutableStateListOf<String>()

    val count get() = uuids.size

    fun has(uuid: String) = uuid in uuids

    fun toggle(uuid: String) {
        if (!uuids.remove(uuid)) uuids.add(uuid)
    }

    /** Tick all of these (or none of them, when they are all ticked already). */
    fun toggleAll(all: List<String>) {
        if (all.isNotEmpty() && all.all { has(it) }) uuids.removeAll(all.toSet()) else all.filter { !has(it) }.forEach { uuids.add(it) }
    }

    fun clear() = uuids.clear()

    /** Keep only the ones still [present]. */
    fun keep(present: Set<String>) {
        if (uuids.any { it !in present }) uuids.retainAll(present)
    }
}

const val HISTORY_MAX = 20

private const val HISTORY_KEY = "history"
private const val SHOW_HIDDEN_KEY = "show-hidden-reports"
private const val SHOW_DEFAULT_KEYS_KEY = "show-default-keys"

/** Long uuids make the "last command" line unreadable; the first 8 characters resolve the same way. */
fun shortenUuids(s: String): String =
    Regex("\\b([0-9a-f]{8})-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\\b").replace(s) { it.groupValues[1] }

// A line typed with `task` in front (the engine drops it) is headed by one `task`, not two.
private fun titleOf(input: CliInput) =
    input.args?.let(::previewLine) ?: "task ${(input.line ?: "").replace(Regex("^task(\\s+|$)"), "")}".trim()

/** The heading a statement of a line draws: the whole line for the first, none (null) for the ones under it. */
class ChainHeading(val heading: String?)

private fun hookText(lines: List<HookLine>) = saidText(lines)

/**
 * What the screens show and what they can ask: the counterpart of `web/src/lib/store.svelte.ts`. All Taskwarrior behaviour is
 * the engine's; this only keeps the answers, the state of the requests and what the person is looking at.
 */
class Store(
    private val tw: Tw,
    private val port: EnginePort,
    private val vault: Vault,
    val sync: SyncController,
    private val scope: CoroutineScope,
    private val clock: Clock,
    private val prefs: Prefs = MemoryPrefs(),
    reminders: ReminderHost? = null,
    /** What the phone does with files, when it can: pick one to read, keep one. */
    val files: FileHost? = null,
) {
    /** Whether a newer version of the app is out (Updates.kt). */
    val updates = UpdateState(prefs, clock)

    /** Reminders: the options, the running task, and what is due while the app is open (the phone's alarm does the rest). */
    val notifier = Notifier(this, tw, prefs, scope, clock, reminders)

    // ---- Getting started
    var setup by mutableStateOf(Setup.Checking)
        private set

    /** Why the engine could not start. */
    var error by mutableStateOf<String?>(null)
        private set

    // ---- Settings
    var config by mutableStateOf<ConfigResponse?>(null)
        private set
    var configError by mutableStateOf<String?>(null)
        private set

    /** The app's own `settings.json`, read (null until it has been). */
    var appSettings by mutableStateOf<ParsedSettings?>(null)
        private set

    val taskCommands: List<TaskCommand> get() = appSettings?.commands ?: emptyList()

    /** What a task's menus offer to run on it: the task commands, then the taskrc's own aliases. */
    val menuCommands: List<TaskCommand> get() =
        taskCommands + aliasCommands(config?.config?.settings.orEmpty(), taskCommands, appSettings?.aliasIcons.orEmpty())

    /** Which device's own settings this phone uses (spec 0027); null before it has any. */
    var deviceId by mutableStateOf(prefs.get(DEVICE_ID_KEY))
        private set

    /** This device's own settings, read (null: none, or not read yet). */
    var deviceRaw by mutableStateOf<JsonObject?>(null)
        private set

    /** What is being asked about this device's settings (its ID, or which device's to use). */
    var deviceAsk by mutableStateOf<DeviceAsk?>(null)

    /** What this device uses: `settings.json` with its own settings laid over it. */
    val effectiveSettings: ParsedSettings? by derivedStateOf {
        val d = deviceRaw
        val a = appSettings
        if (d != null && a != null) parseSettings(serializeSettings(mergeDevice(a.raw, d))) else a
    }

    /** The keys of a hardware keyboard: the defaults, then `keys` and `mobile.keys` of `settings.json`, then this device's. */
    val keymap: Keymap by derivedStateOf { resolveKeymap(effectiveSettings?.raw ?: JsonObject(emptyMap())) }

    /** The boards in `settings.json`: pages of numbers, tables and charts. */
    val boards: List<Board> get() = appSettings?.boards ?: emptyList()

    /** The kanbans in `settings.json` (spec 0026), and whether they are on. */
    val kanbanSettings: KanbanSettings get() = appSettings?.kanban ?: KanbanSettings()
    /** Each kanban as it is drawn: its own settings, else Kanban's. */
    val kanbans: List<Kanban> get() = kanbanSettings.let { s -> s.kanbans.map { resolveKanban(s, it) } }

    /** Where the app opens: a report or a board of `settings.json`, or `next` when it says nothing. */
    val homepage: Homepage? get() = effectiveSettings?.homepage

    /** How the app draws things, from `settings.json`: the numeric UDAs shown as progress bars, by name. */
    val appearance: Appearance get() = appSettings?.appearance ?: Appearance()

    /** For each transformation's condition, the UUIDs of the tasks it matches, as last asked ([resolveConditions]). */
    var conditionTasks by mutableStateOf<Map<String, List<String>>>(emptyMap())

    /** What the engine said no to in a condition, one line each. */
    var conditionErrors by mutableStateOf<List<String>>(emptyList())

    /**
     * The transformations as the cells and Markdown helpers take them (spec 0030): each with a condition carries the tasks
     * it matches, so it runs only on those; one not asked yet runs on none.
     */
    val rules: List<Transformation>
        get() = appearance.transformations.map { r -> r.condition?.let { r.copy(tasks = conditionTasks[it] ?: emptyList()) } ?: r }

    /**
     * Ask which tasks each transformation's condition matches: `( <condition> ) _uuids`, once per condition, which counts
     * every status and no context, as `task` does. After the settings are read and after every change.
     */
    suspend fun resolveConditions() {
        val tasks = LinkedHashMap<String, List<String>>()
        val errors = mutableListOf<String>()
        for (c in appearance.transformations.mapNotNull { it.condition }.distinct()) {
            tasks[c] = emptyList()
            try {
                val args = listOf("rc.verbose=nothing", "(") + rustHelpers().splitWords(c) + listOf(")", "_uuids")
                when (val r = tw.run(args = args).result) {
                    is CliResult.Text -> tasks[c] = r.value.lines.map { it.trim() }.filter { it.isNotEmpty() }
                    is CliResult.Error -> errors += "condition $c: ${r.value.message}"
                    else -> {}
                }
            } catch (e: Exception) {
                errors += "condition $c: ${e.message ?: e.toString()}"
            }
        }
        conditionTasks = tasks
        conditionErrors = errors
    }
    val reports: List<ReportMeta> get() = config?.reports ?: emptyList()

    /** The report a page opens when nothing names one: the one `default.command` names ([defaultReport]). */
    val defaultReport: String get() = defaultReport(config?.config?.settings, reports)

    /** The report a calendar day opens its tasks in: `calendar.details.report`'s ([calendarReport]). */
    val calendarReport: String get() = calendarReport(config?.config?.settings, reports)

    /** Reports named `_something` are hidden helpers: left out of the lists to pick from unless this is on. */
    var showHiddenReports by mutableStateOf(prefs.get(SHOW_HIDDEN_KEY) == "1")
        private set

    val offeredReports: List<ReportMeta> get() = offeredReports(reports, showHiddenReports, report)

    /** Whether there are any to show or hide, so the switch is only there when it does something. */
    val hasHiddenReports: Boolean get() = reports.any { isHiddenReport(it.name) }

    val udas: List<UdaDef> get() = config?.config?.udas?.values?.toList() ?: emptyList()

    /** The taskrc's `confirmation` (on unless turned off): the delete buttons ask before they delete. */
    val confirmation: Boolean
        get() = config?.config?.settings?.get("confirmation")?.trim()?.let { Regex("^(1|y|yes|on|true)$", RegexOption.IGNORE_CASE).matches(it) } ?: true

    val localOnly get() = vault.localOnly

    // ---- What is on screen
    var view by mutableStateOf(View.Tasks)
    var settingsTab by mutableStateOf(SettingsTab.Taskrc)
    /** The file of the taskrc folder the taskrc tab shows (null: the main taskrc). */
    var settingsFile by mutableStateOf<String?>(null)

    /** The board the Boards page shows (null: the list of boards). */
    var boardId by mutableStateOf<String?>(null)

    /** The kanban the Kanban page shows (null: the list of kanbans). */
    var kanbanId by mutableStateOf<String?>(null)

    /** The report it is shown on in place of its own, for this visit (null: its own). */
    var kanbanReport by mutableStateOf<String?>(null)

    /** The filter typed above a kanban, by its id, in place of its own while the page is open (nothing saved). */
    val kanbanFilters = mutableStateMapOf<String, String>()

    /** The same for its Completed since. */
    val kanbanSince = mutableStateMapOf<String, String>()

    /** The board being changed, if one is (a draft: nothing is kept until it is saved). */
    var boardEditor by mutableStateOf<BoardEditor?>(null)

    /** The report in focus, and the extra filter on it. Running a report in the console sets these too. */
    var report by mutableStateOf(TASKWARRIOR_DEFAULT_COMMAND)
    var filter by mutableStateOf("")

    /** The live table of the Tasks view: the report currently in focus. */
    var live by mutableStateOf<Entry?>(null)
        private set

    /** The console's scrollback (the commands that are not reports). */
    val entries = mutableStateListOf<Entry>()
    val panels = mutableStateMapOf<Panel, Entry>()

    /** The filter on the Projects and Tags pages. They start as the pending tasks; taking that away brings in finished ones. */
    var projectsFilter by mutableStateOf("status.not:completed status.not:deleted status.not:recurring")
    var tagsFilter by mutableStateOf("status.not:completed status.not:deleted status.not:recurring")
    var summaryFilter by mutableStateOf("")
    var calendarFilter by mutableStateOf("")
    var burndownFilter by mutableStateOf("")
    var burndownPeriod by mutableStateOf("daily")

    /** The tag the Tags page should show (`n` changes on every request, so asking for the same tag again still reacts). */
    var tagFocus by mutableStateOf<Pair<String, Int>?>(null)
        private set
    var projectFocus by mutableStateOf<Pair<String, Int>?>(null)
        private set

    val selection = Selection()

    var detail by mutableStateOf<DetailRef?>(null)
    var editing by mutableStateOf<EditRef?>(null)
    /** tasksh's review, drawn as a card over the page while it is going. */
    val review = ReviewSession(this)
    var adding by mutableStateOf<AddRef?>(null)
    var notifyOpen by mutableStateOf(false)

    /** Whether the slide-over menu is open (the system's back button closes it). */
    var menuOpen by mutableStateOf(false)

    /** Text typed at the console line and not yet run; and a request for it to take this text and the focus. */
    var promptLine by mutableStateOf("")
    /** A line of several statements is running: the prompt is back when the last of them has ended. */
    var chainBusy by mutableStateOf(false)
        private set
    private val waiting = HashMap<Int, CompletableDeferred<Unit>>()
    private var aborted = false
    /** The heading of the line that runs, and whether an entry has shown it yet. */
    private var heading = ""
    private var headingShown = false
    var promptRequest by mutableStateOf<Pair<String, Int>?>(null)
        private set

    // ---- Messages
    var toast by mutableStateOf<Toast?>(null)
        private set

    /** The question being asked, if any. */
    var ask by mutableStateOf<Ask?>(null)
        private set

    /** The question of where the tasks on the phone go, while a new connection is being tried. */
    var switchAsk by mutableStateOf<SwitchAsk?>(null)
        private set

    /** The most recent command run, whether typed or driven by the screens. Shown above the prompt. */
    var lastCommand by mutableStateOf("")
        private set

    /** The last [HISTORY_MAX] commands, oldest first; what the arrows walk. */
    var history by mutableStateOf(loadHistory())
        private set

    // ---- What completion knows
    var projects by mutableStateOf(emptyList<String>())
        private set
    var tags by mutableStateOf(emptyList<String>())
        private set
    var tasks by mutableStateOf(emptyList<TaskRef>())
        private set

    /** Now, in seconds, kept fresh every half minute so relative dates ("due in 2d") stay right without asking again. */
    var now by mutableStateOf(clock.nowSeconds().toLong())
        private set

    /** Bumped after every successful write, for views that show a single task. */
    var rev by mutableStateOf(0)
        private set

    val utcOffset get() = clock.utcOffsetSeconds()

    fun offsetAt(epoch: Long) = clock.offsetAt(epoch)

    /** Open the one-line add, with [line] typed in it already. */
    fun quickAdd(line: String = "") {
        adding = AddRef((adding?.n ?: 0) + 1, quick = true, line = line)
    }

    /** Open the full add form, starting from the fields of a line already broken down (or empty). */
    fun addWithForm(seed: FormSeed? = null) {
        adding = AddRef((adding?.n ?: 0) + 1, quick = false, seed = seed)
    }

    val vocab: Vocab
        get() = Vocab(
            reports = reports.map { ReportName(it.name, it.description) },
            projects = projects,
            tags = tags,
            udas = udas,
            tasks = tasks,
            contexts = config?.config?.contexts?.keys?.toList() ?: emptyList(),
        )

    private var nextId = 1
    private var toastJob: Job? = null
    private var lastWasLive = false

    init {
        // What another device did arrives with a sync: draw again what is on screen.
        sync.onChanged = {
            written()
            live?.let { e -> scope.launch { exec(e) } }
        }
        // The device took settings or hooks from the bucket (it keeps them in step when asked to): read them again.
        sync.onSettingsChanged = { scope.launch { settingsChanged(); loadAppSettings() } }
    }

    /**
     * Run something for the app, not for a screen: a command from the prompt changes the page (and so removes the prompt that
     * sent it), and a tick on a card removes the card, neither of which may cancel what they started.
     */
    fun go(block: suspend Store.() -> Unit): Job = scope.launch { block() }

    /** Run [args] for the Export button (`<filter> export <report>`): its answer, kept out of the console. */
    suspend fun exportTasks(args: List<String>): CliResult = tw.run(args = args).result

    /** The Export dialog's last choice, as kept on this device ([keepExportChoice]). */
    fun exportChoice(): String? = prefs.get(EXPORT_CHOICE_KEY)

    fun keepExportChoice(text: String) = prefs.put(EXPORT_CHOICE_KEY, text)

    /** Now in seconds, fresh (not the half-minute value of [now]): for a timer. */
    fun clockNow(): Long = clock.nowSeconds().toLong()

    fun tick() {
        now = clock.nowSeconds().toLong()
    }

    // ---- Getting started

    /** Decide what comes first: the connection screen, or the tasks. */
    fun begin() {
        if (vault.connection() == null && !vault.localOnly) setup = Setup.NeedsConnection else boot()
        // Once a day, and said once for each new version; Settings has the way to download it.
        scope.launch { updates.checkWhenDue()?.let { notify("Meghnaad ${it.version} is out: Settings has the download.") } }
    }

    /**
     * Keep the connection and try it: a first sync fetches the tasks, and a wrong key or secret says so. Returns what went
     * wrong, or null when it worked (and the app goes on to start).
     */
    suspend fun connect(connection: Connection): String? {
        connection.problem()?.let { return it }
        vault.saveConnection(connection)
        vault.localOnly = false
        trySync()?.let {
            vault.clearConnection()
            return it
        }
        connectionVersion++
        // Connecting from Settings (the engine is running): keep going. From the first screen: start.
        if (setup == Setup.Ready) written() else boot()
        return null
    }

    /**
     * A sync to try a connection with: null when it worked, otherwise why not. When the phone's tasks were synced somewhere
     * else before, the person is asked what to do with them first (the engine has changed nothing until they say).
     */
    private suspend fun trySync(): String? {
        var result = sync.request().await()
        val why = sync.error
        if (result.isFailure && why?.startsWith(BACKEND_CHANGED) == true) {
            val q = SwitchAsk(why.removePrefix(BACKEND_CHANGED).removePrefix(":").trim().replaceFirstChar { it.uppercase() } + ".")
            switchAsk = q
            val how = q.answer.await()
            if (switchAsk === q) switchAsk = null
            how ?: return "Nothing was changed: the tasks stay as they were."
            result = sync.request(how).await()
        }
        return if (result.isFailure) sync.error ?: "Could not connect." else null
    }

    fun answerSwitch(how: String?) {
        switchAsk?.answer?.complete(how)
    }

    /** Where this phone syncs to, for the Sync tab: no secret is in it. Null when it is not connected. */
    val connectionInfo: ConnectionInfo? get() = if (connectionVersion >= 0) vault.connection()?.info() else null

    /**
     * Change the connection: what is left blank keeps its value (the keys are never shown, so they are not typed again to change
     * the address). It is tried with a sync; when that fails the connection that worked is put back. Returns what went wrong, or null.
     */
    suspend fun changeConnection(endpoint: String, bucket: String, region: String, accessKey: String, secretKey: String, secret: String): String? {
        val old = vault.connection() ?: return "Not connected."
        val next = Connection.typed(
            endpoint.ifBlank { old.endpoint }, bucket.ifBlank { old.bucket }, region,
            accessKey.ifBlank { old.accessKey }, secretKey.ifBlank { old.secretKey }, secret.ifBlank { old.encryptionSecret },
        ).copy(server = old.server)
        return replaceConnection(old, next)
    }

    /**
     * Change a sync server connection, and the optional bucket that keeps the shared files: blank keeps what was there, except
     * the bucket's address and name, which are shown and typed (all of them blank takes the bucket away).
     */
    suspend fun changeServer(
        url: String, clientId: String, secret: String,
        endpoint: String, bucket: String, region: String, accessKey: String, secretKey: String,
    ): String? {
        val old = vault.connection() ?: return "Not connected."
        val was = old.server ?: return "Not connected to a sync server."
        val dropBucket = endpoint.isBlank() && bucket.isBlank()
        val next = Connection.typedServer(
            url.ifBlank { was.url }, clientId.ifBlank { was.clientId }, secret.ifBlank { old.encryptionSecret },
            endpoint, bucket, region,
            if (dropBucket) "" else accessKey.ifBlank { old.accessKey },
            if (dropBucket) "" else secretKey.ifBlank { old.secretKey },
        )
        return replaceConnection(old, next)
    }

    /** Change a git connection: blank keeps what was there (the token is never shown, so it is not typed again). */
    suspend fun changeGit(api: String, repo: String, branch: String, token: String, secret: String): String? {
        val old = vault.connection() ?: return "Not connected."
        val was = old.git ?: return "Not connected to a git repository."
        val next = Connection.typedGit(
            api.ifBlank { was.api }, repo.ifBlank { was.repo }, branch.ifBlank { was.branch },
            token.ifBlank { was.token }, secret.ifBlank { old.encryptionSecret },
        )
        return replaceConnection(old, next)
    }

    /** Try [next] with a sync, and keep it; when that fails, [old] is put back. Returns what went wrong, or null. */
    private suspend fun replaceConnection(old: Connection, next: Connection): String? {
        next.problem()?.let { return it }
        if (next == old) return null
        vault.saveConnection(next)
        trySync()?.let {
            vault.saveConnection(old)
            connectionVersion++
            return it
        }
        connectionVersion++
        written()
        return null
    }

    /** Go on without a bucket: the tasks stay on this device, and a connection can be made later in Settings. */
    fun useLocally() {
        vault.localOnly = true
        boot()
    }

    /** Ask first: throwing the copy away loses any change that has not reached the bucket yet. */
    fun requestStartOver() {
        scope.launch {
            val sure = confirmAsk(
                "This throws away this phone's copy of your tasks, including any change that has not reached the server yet, and loads them again from the server. Continue?",
                yes = "Start over",
                no = "Cancel",
            )
            if (sure) startOver()
        }
    }

    /** Throw the copy kept on this device away and load the tasks again from the bucket (for when the two disagree). */
    fun startOver() {
        scope.launch {
            try {
                port.forget()
                sync.request().await()
                written()
                live?.let { exec(it) }
            } catch (e: Exception) {
                notify(e.message ?: e.toString(), bad = true)
            }
        }
    }

    private fun boot() {
        setup = Setup.Starting
        scope.launch {
            try {
                loadConfig(first = true)
                // With nothing kept here the tasks come from the bucket before the first command is answered; an unreachable
                // bucket is no reason to stop: the app starts empty and says why it has not synced.
                if (port.restored) sync.request() else sync.request().await()
                setup = Setup.Ready
                loadAppSettings()
                // The home page, unless the app was opened for a task or a link.
                if (launchTask == null && launchLink == null) goHome()
                notifier.start()
                launchTask?.let { launchTask = null; openDetail(it) }
                launchLink?.let { launchLink = null; openPlace(it) }
            } catch (e: Exception) {
                error = e.message ?: e.toString()
                setup = Setup.Failed
            }
        }
    }

    // ---- Settings

    /** Read the settings (and give them to the engine): it cannot run a command before this. */
    suspend fun loadConfig(first: Boolean = false) {
        try {
            config = tw.start()
            configError = null
            if (!first) refreshNames() else scope.launch { refreshNames() }
        } catch (e: Exception) {
            configError = e.message ?: e.toString()
            if (first) throw e
        }
    }

    /** What each section of [board] shows now: their filters run, their numbers worked out (see [loadBoard]). */
    suspend fun loadBoardData(board: Board): Map<String, SectionData> {
        val cfg = config?.config
        return loadBoard(tw, board, boardZone(), defaultReport) { contextWords(it, cfg) }
    }

    /** What a selection control offers: the values its source has (`choicesOf`), a UDA's in the order of its values. */
    suspend fun selectChoices(c: Control): List<String> = choicesOf(tw, c, udas.firstOrNull { it.name == c.source }?.values)

    /** What a board needs to cut dates into periods and to work out its date ranges: the zone now in force, the first day of the week, and today. */
    fun boardZone(): Zone = boardZone(config?.config?.settings, clock.utcOffsetSeconds(), clock.nowSeconds())

    /**
     * Open the home page the settings choose. Unforced, only from the front page: a person who has already gone somewhere is
     * left there, and nothing chosen is `next`, which is where the app begins. Forced, it is where the logo goes, whatever was
     * shown. A report or board that is not there any more is no choice.
     */
    fun goHome(force: Boolean = false) {
        if (!force && (view != View.Tasks || detail != null || homepage == null)) return
        if (force) {
            // Going home leaves whatever is open over the page: a task, an unsaved board draft, a selection, the menu.
            detail = null
            boardEditor = null
            selection.clear()
            menuOpen = false
        }
        val home = homepage
        when {
            home?.board != null && boards.any { it.id == home.board } -> {
                boardId = home.board
                view = View.Boards
            }
            home?.kanban != null && kanbanSettings.enabled && kanbans.any { it.id == home.kanban } -> {
                kanbanId = home.kanban
                kanbanReport = null
                view = View.Kanban
            }
            home?.report != null && reports.any { it.name == home.report } -> {
                report = home.report
                view = View.Tasks
            }
            force -> {
                report = defaultReport
                view = View.Tasks
            }
        }
    }

    /** Save the boards (the rest of `settings.json` as it was) and read them back. Throws what the engine refused. */
    suspend fun saveBoards(next: List<Board>, homepage: Homepage? = null, setHomepage: Boolean = false) {
        val text = serializeBoards(appSettings?.raw ?: JsonObject(emptyMap()), next, homepage, setHomepage)
        if (text.encodeToByteArray().size > MAX_SETTINGS_BYTES) error("The settings would be larger than ${MAX_SETTINGS_BYTES / 1024} KB.")
        request("PUT", "/api/settings", text)
        loadAppSettings()
    }

    /**
     * Save the kanbans (the rest of `settings.json` as it was), and the task commands too when given (the automatic setup's
     * moves), in one write; then read them back. Throws what the engine refused.
     */
    suspend fun saveKanban(next: KanbanSettings, commands: List<TaskCommand>? = null) {
        val raw = appSettings?.raw ?: JsonObject(emptyMap())
        val base = if (commands == null) raw else Json.parseToJsonElement(serializeSettings(raw, commands)).jsonObject
        val text = serializeKanban(base, next)
        if (text.encodeToByteArray().size > MAX_SETTINGS_BYTES) error("The settings would be larger than ${MAX_SETTINGS_BYTES / 1024} KB.")
        request("PUT", "/api/settings", text)
        loadAppSettings()
    }

    /**
     * What a kanban shows (spec 0026): its report run once per column over the kanban's filters ([columnArgs]), each task in
     * the first column that has it, and once more for Other. Throws what the engine refused.
     */
    /** The tasks placed in the kanban's columns, and the report over the whole kanban (its columns, order and groups). */
    suspend fun loadKanban(k: Kanban, v: KanbanView): Pair<Placed, ReportResult> {
        suspend fun ask(args: List<String>): ReportResult = when (val r = tw.run(args = args).result) {
            is CliResult.Report -> r.value
            is CliResult.Error -> throw EngineError(r.value.message)
            else -> throw EngineError("${v.report} is not a report.")
        }
        val results = k.columns.map { ask(columnArgs(v, it)) }
        val all = ask(columnArgs(v, null))
        return placeTasks(results.map { it.rows }, all.rows) to all
    }

    /** Save how the app draws things, the rest of `settings.json` as it was. Throws what the engine refused. */
    suspend fun saveAppearance(appearance: Appearance) {
        request("PUT", "/api/settings", serializeAppearance(appSettings?.raw ?: JsonObject(emptyMap()), appearance))
        loadAppSettings()
    }

    /** Save the whole of `settings.json` as the Keybindings tab edited it. Throws what the engine refused. */
    suspend fun saveKeys(settings: JsonObject) {
        val text = serializeSettings(settings)
        if (text.encodeToByteArray().size > MAX_SETTINGS_BYTES) error("The settings would be larger than ${MAX_SETTINGS_BYTES / 1024} KB.")
        request("PUT", "/api/settings", text)
        loadAppSettings()
    }

    /** Save `settings.json` as written (the General tab's box, which a paste replaces). Throws what the engine refused. */
    suspend fun saveSettingsFile(text: String) {
        request("PUT", "/api/settings", text)
        loadAppSettings()
    }

    /** Save where the app opens (null: `next`), the rest of `settings.json` as it was. Throws what the engine refused. */
    suspend fun saveHomepage(homepage: Homepage?) {
        request("PUT", "/api/settings", serializeHomepage(appSettings?.raw ?: JsonObject(emptyMap()), homepage))
        loadAppSettings()
    }

    /**
     * Read `settings.json`, brought to the latest version and saved so when it was older. A failure leaves what was
     * there: the commands are a convenience, not needed to work.
     */
    suspend fun loadAppSettings() {
        try {
            val (status, body) = tw.request("GET", "/api/settings")
            var text = if (status in 200..299) body else ""
            val raw = runCatching { engineJson.parseToJsonElement(text) as? JsonObject }.getOrNull()
            raw?.let(::migrateSettings)?.let { migrated ->
                text = serializeSettings(migrated)
                // Not saved is not lost: the old file is brought up to date the same way next time.
                runCatching { tw.request("PUT", "/api/settings", text) }
            }
            appSettings = parseSettings(text)
        } catch (e: Exception) {
            if (appSettings == null) appSettings = parseSettings("")
        }
        loadDevice()
        resolveConditions()
    }

    /** Read this device's own settings again (none: everyone's alone). A failure leaves what was there. */
    suspend fun loadDevice() {
        val id = deviceId ?: return run { deviceRaw = null }
        try {
            val (status, body) = tw.request("GET", "/api/settings/devices/$id")
            val raw = if (status in 200..299) engineJson.parseToJsonElement(body) as? JsonObject else null
            if (deviceId == id) deviceRaw = raw?.let { migrateSettings(it) ?: it }
            deviceReminders(deviceRaw)?.let { notifier.adopt(it) }
        } catch (e: Exception) {
            // Kept as it was: the next read tries again.
        }
    }

    /** The devices that have settings of their own. */
    suspend fun listDevices(): List<String> {
        val body = request("GET", "/api/settings/devices")
        val o = engineJson.parseToJsonElement(body) as? JsonObject
        return (o?.get("devices") as? kotlinx.serialization.json.JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.content } ?: emptyList()
    }

    /** Use the settings of device [id] from now on (null: none, everyone's alone). Nothing is written. */
    suspend fun useDevice(id: String?) {
        deviceId = id
        prefs.put(DEVICE_ID_KEY, id)
        deviceRaw = null
        loadDevice()
    }

    /**
     * Save this device's own settings as [device] under [id]; a new ID that was another's renames it, and the first save
     * carries the phone's reminders into the file. Throws what the engine refused.
     */
    suspend fun saveDevice(device: JsonObject, id: String? = deviceId) {
        id ?: error("Give this device an ID first.")
        val first = deviceRaw == null
        val file = deviceFile(device, id, appSettings?.raw?.get("version"), if (first) notifier.settings else null)
        val text = serializeSettings(file)
        if (text.encodeToByteArray().size > MAX_SETTINGS_BYTES) error("The settings would be larger than ${MAX_SETTINGS_BYTES / 1024} KB.")
        val from = deviceId?.takeIf { deviceRaw != null && it != id }
        request("PUT", "/api/settings/devices/$id" + (from?.let { "?from=$it" } ?: ""), text)
        deviceId = id
        prefs.put(DEVICE_ID_KEY, id)
        deviceRaw = file
    }

    /** Save the device's file as written (the General tab's box), its ID kept. Throws what the engine refused. */
    suspend fun saveDeviceText(text: String) {
        val id = deviceId ?: error("Give this device an ID first.")
        request("PUT", "/api/settings/devices/$id", text)
        loadDevice()
    }

    /** Take device [id]'s settings away; this phone uses everyone's again when it was this one's. */
    suspend fun deleteDevice(id: String) {
        request("DELETE", "/api/settings/devices/$id")
        if (deviceId == id) useDevice(null)
    }

    /**
     * The saved settings changed (the taskrc page, `config`): read them again, and draw again what is on screen, since they
     * can change what it shows (colours, a UDA, a report, `dateformat`).
     */
    suspend fun settingsChanged() {
        loadConfig()
        live?.let { exec(it) }
        rev++
    }

    /** The Keybindings tab shows the default keys too, not only the user's. */
    var showDefaultKeys by mutableStateOf(prefs.get(SHOW_DEFAULT_KEYS_KEY) == "1")
        private set

    fun showDefaultKeys(on: Boolean) {
        showDefaultKeys = on
        prefs.put(SHOW_DEFAULT_KEYS_KEY, if (on) "1" else "0")
    }

    fun showHidden(on: Boolean) {
        showHiddenReports = on
        prefs.put(SHOW_HIDDEN_KEY, if (on) "1" else "0")
    }

    /**
     * The filter typed above a board to look at it another way, by the board's id: it takes the place of the board's own filter
     * while the app is open (nothing saved). A board not here shows its own (BoardFilter.svelte).
     */
    val boardFilters = mutableStateMapOf<String, String>()

    /**
     * The values set for a board's controls, by board id and then control name: they take the place of the board's own while the
     * app is open (nothing saved). A control not here has its own.
     */
    val boardControls = mutableStateMapOf<String, Map<String, Control>>()

    // ---- Each page's own context

    /** The context each page chose (a name, or `none`); a page not here follows the active one. Kept on this device. */
    val contextChoices = mutableStateMapOf<String, String>().also { it.putAll(loadChoices(prefs.get(CONTEXT_CHOICES_KEY))) }

    /** The context that is active for the console, and for every page that follows it. */
    val activeContext: String? get() = config?.config?.activeContext

    /** What [scope] chose, or null to follow the active context. A context that is gone no longer counts. */
    fun contextChoice(scope: String): String? {
        val c = contextChoices[scope] ?: return null
        if (c == NO_CONTEXT) return c
        val known = config?.config?.contexts
        return if (known == null || c in known) c else null
    }

    fun setContextChoice(scope: String, choice: String?) {
        if (choice.isNullOrEmpty()) contextChoices.remove(scope) else contextChoices[scope] = choice
        prefs.put(CONTEXT_CHOICES_KEY, saveChoices(contextChoices.toMap()))
    }

    /** The context in force on a page: its own choice, else the active one; null for none. */
    fun contextIn(scope: String): String? = (contextChoice(scope) ?: activeContext)?.takeIf { it != NO_CONTEXT }

    // ---- Names for completion

    /**
     * The project and tag names offered for completion come from the tasks on screen, which is only some of them. Ask for all of
     * them: `_names` is `_tags` and `_projects` in one request (the lists follow `complete.all.tags` and `list.all.projects`).
     */
    suspend fun refreshNames() {
        val value = try {
            (tw.run(args = listOf("_names")).result as? CliResult.Json)?.value as? JsonObject
        } catch (e: Exception) {
            null
        } ?: return
        fun names(x: kotlinx.serialization.json.JsonElement?) =
            (x as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content } ?: emptyList()
        val newTags = names(value["tags"])
        val newProjects = names(value["projects"])
        if (newTags.isEmpty() && newProjects.isEmpty()) return
        val virtual = VIRTUAL_TAGS.toSet()
        tags = (tags + newTags.filter { it !in virtual }).toSet().sorted()
        val all = projects.toMutableSet()
        for (p in newProjects) {
            val parts = p.split('.')
            for (i in 1..parts.size) all += parts.take(i).joinToString(".")
        }
        projects = all.sorted()
    }

    /** Learn project, tag and task names from rows we have seen, for completion and helpers. */
    private fun learn(rows: List<Row>) {
        val ps = projects.toMutableSet()
        val ts = tags.toMutableSet()
        val known = tasks.associateBy { it.uuid }.toMutableMap()
        for (r in rows) {
            r.project?.let { p ->
                // Offer every ancestor too: Home.Kitchen implies Home.
                val parts = p.split('.')
                for (i in 1..parts.size) ps += parts.take(i).joinToString(".")
            }
            ts += r.tags
            known[r.uuid] = TaskRef(r.id, r.uuid, r.description)
        }
        projects = ps.sorted()
        tags = ts.sorted()
        tasks = known.values.toList()
    }

    // ---- History and messages

    /**
     * Record a command as "last run" and in the history. Live-table updates (typing a filter) are [replaceable]: each replaces the
     * previous one, so half-typed filters do not flood the 20 slots.
     */
    fun remember(cmd: String, replaceable: Boolean = false) {
        val text = cmd.replace(Regex("^task\\s+"), "").trim()
        if (text.isEmpty()) return
        lastCommand = shortenUuids("task $text")
        // Only a live update replaces the previous live update; a real command keeps it.
        val base = if (replaceable && lastWasLive) history.dropLast(1) else history
        history = (base.filter { it != text } + text).takeLast(HISTORY_MAX)
        lastWasLive = replaceable
        saveHistory()
    }

    /**
     * A refused `config` line may have carried a secret. Keep the command and the name, drop the value from everywhere the app
     * remembers it: the scrollback, the "last command" line and the saved history.
     */
    private fun redact(e: Entry) {
        val typed = e.input.line ?: previewLine(e.input.args ?: emptyList())
        val text = typed.replace(Regex("^task\\s+"), "").trim()
        val words = text.split(Regex("\\s+"))
        val at = words.indexOf("config")
        val safe = if (at < 0 || words.size <= at + 2) text else (words.take(at + 2) + "…").joinToString(" ")
        e.title = "task $safe"
        e.input = CliInput(line = safe)
        lastCommand = e.title
        history = history.map { if (it == text) safe else it }
        saveHistory()
    }

    private fun loadHistory(): List<String> = try {
        engineJson.decodeFromString(ListSerializer(String.serializer()), prefs.get(HISTORY_KEY) ?: "[]").takeLast(HISTORY_MAX)
    } catch (e: Exception) {
        emptyList()
    }

    private fun saveHistory() = prefs.put(HISTORY_KEY, engineJson.encodeToString(ListSerializer(String.serializer()), history))

    fun notify(text: String, bad: Boolean = false) {
        val t = Toast(text, bad)
        toast = t
        toastJob?.cancel()
        toastJob = scope.launch {
            delay(if (bad) 7000 else 3500)
            if (toast === t) toast = null
        }
    }

    /**
     * Run [work], which a form is waiting on too (waitOrRelease in store.svelte.ts). A hook can make it slow, so after [afterMs] the form is let go
     * ([release]) and a toast says [text] until the work ends and tells how it went in the usual way. The work goes on in the store's own scope, so
     * it outlives the form. [Released.released] says whether the form was let go, in which case it is for the caller to bring it back if the work was refused.
     */
    suspend fun <T> waitOrRelease(text: String, release: () -> Unit, afterMs: Long = 1000, work: suspend () -> T): Released<T> {
        val job = scope.async { work() }
        if (withTimeoutOrNull(afterMs) { job.join(); true } == true) return Released(job.await(), false)
        release()
        toastJob?.cancel()
        val busy = Toast(text, busy = true)
        toast = busy
        try {
            return Released(job.await(), true)
        } finally {
            // The outcome has usually replaced it by now; if the work said nothing, it does not stay.
            if (toast === busy) toast = null
        }
    }

    fun dismissToast() {
        toast = null
    }

    /** Put a question to the person and wait for the answer. */
    suspend fun confirmAsk(message: String, yes: String = "Yes", no: String = "No"): Boolean {
        val a = Ask(message, yes, no)
        ask = a
        val answer = a.answer.await()
        if (ask === a) ask = null
        return answer
    }

    fun answerAsk(yes: Boolean) {
        ask?.answer?.complete(yes)
    }

    // ---- Moving about

    /** Open the Settings page, on one of its tabs. */
    fun openSettings(tab: SettingsTab = settingsTab) {
        settingsTab = tab
        view = View.Settings
    }

    /** Show a tag's entry on the Tags page: what a tag chip does wherever it is not toggling a report's filter. */
    fun showTag(tag: String) {
        tagFocus = tag to ((tagFocus?.second ?: 0) + 1)
        detail = null
        view = View.Tags
    }

    /** Show a project's entry on the Projects page (a sub-project opens its parents too). */
    fun showProject(project: String) {
        projectFocus = project to ((projectFocus?.second ?: 0) + 1)
        detail = null
        view = View.Projects
    }

    /** The page took what a chip asked for: coming back to it later should not repeat it. */
    fun focusHandled() {
        tagFocus = null
        projectFocus = null
    }

    /** Told whenever tasks were written (the phone redraws its widgets). */
    var onWritten: (() -> Unit)? = null

    /** The tasks may have changed behind the screen's back (a widget ticked one off): draw what is on screen again. */
    fun reloadFromOutside() {
        if (setup != Setup.Ready) return
        rev++
        live?.let { go { exec(it) } }
    }

    /** A report with a filter, opened from outside (a day of the calendar widget). */
    fun openReport(name: String, filterText: String) {
        view = View.Tasks
        report = name
        filter = filterText
    }

    /** A task to open once the app has started (a notification was tapped while it was not running). */
    private var launchTask: String? = null
    private var launchLink: AppPlace? = null

    /** Open a task from outside (a notification): at once, or when the app is ready. */
    fun openFromOutside(uuid: String) {
        if (setup == Setup.Ready) openDetail(uuid) else launchTask = uuid
    }

    fun openDetail(uuid: String, from: Entry? = null) {
        detail = DetailRef(uuid, from)
    }

    /** A link of this app's (`meghnaad://board/week`, `meghnaad://task/1a2b3c4d`, see Route.kt) opened from outside: at once, or when the app is ready. Anything else is ignored. */
    fun openFromLink(link: String) {
        val place = parseLink(link) ?: return
        if (setup == Setup.Ready) go { openPlace(place) } else launchLink = place
    }

    /** Where the app is, as a link names it: the task in the drawer if one is open, else the page. */
    val place: AppPlace
        get() = detail?.let { AppPlace.TaskAt(it.uuid.take(8)) } ?: when (view) {
            View.Tasks -> AppPlace.Report(report)
            View.Boards -> AppPlace.Boards(boardId)
            View.Kanban -> AppPlace.Kanbans(kanbanId, kanbanReport.takeIf { kanbanId != null })
            View.Settings -> AppPlace.SettingsAt(settingsTab, settingsFile.takeIf { settingsTab == SettingsTab.Taskrc })
            else -> AppPlace.Page(view)
        }

    /** Go where a link says. A report or a board that is not there is told, and the home page opens instead. */
    suspend fun openPlace(place: AppPlace) {
        if (place !is AppPlace.TaskAt) detail = null
        when (place) {
            is AppPlace.TaskAt -> openFromPrefix(place.prefix)
            is AppPlace.Report -> if (reports.any { it.name == place.name }) {
                report = place.name
                view = View.Tasks
            } else {
                notify("There is no report called ${place.name}.", bad = true)
                goHome(force = true)
            }
            is AppPlace.Page -> view = place.view
            is AppPlace.Boards -> if (place.slug == null || boards.any { it.id == place.slug }) {
                boardId = place.slug
                view = View.Boards
            } else {
                notify("There is no board called ${place.slug}.", bad = true)
                goHome(force = true)
            }
            is AppPlace.Kanbans -> when {
                !kanbanSettings.enabled -> {
                    notify("Kanban is off. Set it up in Settings → Kanban.", bad = true)
                    openSettings(SettingsTab.Kanban)
                }
                place.slug != null && kanbans.none { it.id == place.slug } -> {
                    notify("There is no kanban called ${place.slug}.", bad = true)
                    goHome(force = true)
                }
                else -> {
                    kanbanId = place.slug
                    kanbanReport = place.report
                    view = View.Kanban
                }
            }
            is AppPlace.SettingsAt -> {
                if (place.tab != null) settingsFile = place.file
                openSettings(place.tab ?: settingsTab)
            }
        }
    }

    /** Counts up each time the prompt is asked for with `/` (a hardware keyboard): it takes the focus, with its line selected. */
    var promptFocus by mutableStateOf(0)
        private set

    fun focusPrompt() {
        promptFocus++
    }

    /** Put [text] at the console line, with the cursor after it, ready to be carried on. */
    fun requestPrompt(text: String) {
        promptRequest = text to ((promptRequest?.second ?: 0) + 1)
    }

    fun clearEntries() {
        entries.clear()
        // A line that waits for an answer on an entry that is gone ends there.
        aborted = true
        waiting.values.forEach { it.complete(Unit) }
        waiting.clear()
    }

    /**
     * The system's back button, in the order a person expects: close what is on top (a question, a form, the menu), then ends
     * a selection, then goes back to the Tasks page. False when there is nothing to go back from: the app may close.
     */
    fun handleBack(): Boolean {
        when {
            ask != null -> answerAsk(false)
            switchAsk != null -> answerSwitch(null)
            adding != null -> adding = null
            editing != null -> closeEditor()
            detail != null -> detail = null
            review.phase != ReviewPhase.Idle -> review.quit()
            notifyOpen -> notifyOpen = false
            menuOpen -> menuOpen = false
            selection.count > 0 -> selection.clear()
            boardEditor != null -> boardEditor = null
            view == View.Boards && boardId != null -> boardId = null
            view == View.Kanban && kanbanId != null -> kanbanId = null
            view != View.Tasks -> view = View.Tasks
            else -> return false
        }
        return true
    }

    /** Pull down on a page: sync now, then draw again what is on screen (a failure is told, as the banner under the bar says why too). */
    suspend fun pullRefresh() {
        val result = sync.request().await()
        result.exceptionOrNull()?.let { notify("Couldn't sync: ${sync.error ?: it.message}", bad = true) }
        written()
        live?.let { exec(it) }
    }

    // ---- Running commands

    private suspend fun exec(e: Entry, answers: Answers = Answers()): CliResponse? {
        e.loading = true
        e.failure = null
        e.answers = answers
        return try {
            val input = withContext(e.input, e.scope?.let(::contextChoice))
            val res = tw.run(input.line, input.args, answers)
            e.result = res.result
            e.feedback = res.feedback
            when (val r = res.result) {
                is CliResult.Report -> learn(r.value.rows)
                is CliResult.Info -> learn(r.value.tasks)
                else -> Unit
            }
            if (res.wrote) {
                written()
                sync.pushSoon()
            }
            res
        } catch (err: Exception) {
            e.failure = err.message ?: err.toString()
            null
        } finally {
            e.loading = false
            e.at = clock.nowSeconds()
        }
    }

    /** Make [name] and [words] the report in focus and show it in the Tasks view. */
    fun focusReport(name: String, words: List<String>, from: Entry? = null) {
        report = name
        filter = joinWords(words)
        view = View.Tasks
        if (from != null) {
            // Hand over an already-fetched result instead of fetching it again. Only then is the list already showing these
            // arguments; otherwise the Tasks view must run them (marking them as loaded here would make it skip the run
            // and keep showing the previous, unfiltered, list).
            val args = reportArgs(filter, report)
            liveKey = engineJson.encodeToString(ListSerializer(String.serializer()), args)
            liveContext = ""
            live = Entry(nextId++, CliInput(args = args), titleOf(CliInput(args = args)), Scope.Tasks).also {
                it.result = from.result
                it.feedback = from.feedback
                it.at = from.at
            }
        }
    }

    /** The arguments the live table was loaded with, so the same thing is not fetched twice. */
    var liveKey = ""
    /** The context the live table was last fetched in (`""`: the active one), so a changed choice fetches it again. */
    var liveContext = ""
        private set

    /** Print something into the console that is not a command's answer (a review's banner and messages). */
    fun addEntry(title: String, result: CliResult): Entry {
        val e = Entry(nextId++, CliInput(args = emptyList()), title)
        e.result = result
        e.at = clock.nowSeconds()
        entries.add(e)
        return e
    }

    /**
     * Run a command from the console. A report command focuses that report instead of scrolling. [typed] is what was typed when
     * [input] is that with a task command written out: the history keeps it.
     */
    suspend fun run(input: CliInput, typed: String? = null, chain: ChainHeading? = null): Entry {
        // Typed in the Console, a report prints right there. From the bar under the other pages it opens in the Tasks view
        // instead, where it can be sorted and filtered.
        val inConsole = view == View.Console
        val e = Entry(nextId++, input, if (chain != null) chain.heading ?: "" else titleOf(input))
        e.chained = chain != null && chain.heading == null
        e.loading = true
        entries.add(e)
        if (chain == null) remember(typed ?: input.line ?: previewLine(input.args ?: emptyList()))
        val res = exec(e)
        // `config` and `context` rewrite the saved settings: pick them up so the pages follow.
        val name = res?.command?.name
        if (name == "config" || name == "context") {
            if (res.result !is CliResult.Error) settingsChanged() else if (name == "config") redact(e)
        }
        val command = res?.command
        if (command != null && command.report && res.result is CliResult.Report && !inConsole) {
            entries.removeAll { it.id == e.id }
            focusReport(command.name, command.filter, e)
            // The entry that would have shown them is gone.
            if (res.feedback.isNotEmpty()) notify(hookText(res.feedback), bad = res.feedback.any { it.kind == "warn" })
        } else if (res?.wrote == true) {
            // A write from the console changed what the focused report shows.
            live?.let { exec(it) }
        }
        return e
    }

    /**
     * Run the statements of a line one after the other, as a shell does (`&&` after a success, `||` after a failure, `;`
     * always). Each is an entry of its own in the Console, under one heading, the line as it was typed (which is also what the
     * history keeps). A statement that asks a
     * question waits for the answer: yes goes on, no is a failure. Clearing the Console ends the line.
     */
    suspend fun runChain(steps: List<Statement>, typed: String) {
        if (chainBusy) return
        chainBusy = true
        aborted = false
        remember(typed)
        heading = titleOf(CliInput(line = typed))
        headingShown = false
        try {
            runSequence(steps.map { it.join }) { i -> !aborted && runStep(steps[i].line) }
        } finally {
            chainBusy = false
        }
    }

    /** One statement of a line: did it succeed? */
    private suspend fun runStep(line: String): Boolean {
        if (line == "clear" || line == "cls") {
            entries.clear()
            headingShown = false // what comes after it is a new block
            return true
        }
        val shown = if (headingShown) null else heading
        headingShown = true
        val e = run(CliInput(line = line), chain = ChainHeading(shown))
        while (e.result is CliResult.Confirm && !aborted) {
            val answered = CompletableDeferred<Unit>()
            waiting[e.id] = answered
            answered.await()
        }
        return !aborted && e.failure == null && !e.declined && e.result !is CliResult.Error
    }

    /** A question was answered (or the line was abandoned): the statement that waits for it looks again. */
    private fun wake(e: Entry) {
        waiting.remove(e.id)?.complete(Unit)
    }

    /** Run (or run again) the Tasks view's live table. */
    suspend fun runLive(input: CliInput) {
        liveKey = engineJson.encodeToString(ListSerializer(String.serializer()), input.args ?: listOf(input.line ?: ""))
        liveContext = contextChoice(Scope.Tasks).orEmpty()
        val e = live ?: Entry(nextId++, input, titleOf(input), Scope.Tasks).also {
            it.loading = true
            live = it
        }
        e.input = input
        e.title = titleOf(input)
        remember(input.args?.let(::previewLine) ?: input.line ?: "", replaceable = true)
        exec(e)
    }

    /** Run (or run again) what one of the Summary, Calendar or Burndown pages shows. */
    suspend fun runPanel(which: Panel, input: CliInput) {
        val e = panels[which] ?: Entry(nextId++, input, titleOf(input), Scope.panel(which)).also {
            it.loading = true
            panels[which] = it
        }
        e.input = input
        e.title = titleOf(input)
        exec(e)
    }

    /** Run an entry again (after a change), keeping its place. */
    suspend fun refresh(e: Entry) {
        exec(e)
    }

    /** Answer a plain yes/no question on an entry. */
    suspend fun confirm(e: Entry, yes: Boolean) {
        if (!yes) {
            e.result = CliResult.Text(TextResult(listOf("Cancelled.")))
            e.declined = true
            wake(e)
            return
        }
        val res = exec(e, e.answers.copy(confirmed = true))
        wake(e)
        if (res?.wrote == true) live?.let { exec(it) }
    }

    /** Answer a per-task question on an entry with the keys that were ticked. */
    suspend fun answerItems(e: Entry, keys: List<String>) {
        val r = (e.result as? CliResult.Confirm)?.value ?: return
        val more = if (r.ask == "permission") e.answers.copy(approved = keys) else e.answers.copy(extras = keys)
        if (r.ask == "permission" && keys.isEmpty()) e.declined = true
        val res = exec(e, more)
        wake(e)
        if (res?.wrote == true) live?.let { exec(it) }
    }

    /** Something was written: let the views reload, and refresh the completion names if they depend on it. */
    fun written() {
        onWritten?.invoke()
        rev++
        scope.launch { refreshNames() }
        // A task may have moved in or out of a transformation's condition.
        scope.launch { resolveConditions() }
        if (setup == Setup.Ready) notifier.pollSoon()
    }

    /**
     * A button that stands for a line of statements (a task command with `&&`, `||` or `;`): each runs as [act] would run it, and
     * it succeeds when it was neither refused nor left unanswered.
     */
    suspend fun actSteps(from: Entry?, steps: List<CommandStep>): Boolean =
        runSequence(steps.map { it.join }) { i ->
            val res = act(from, steps[i].words)
            res != null && res.result !is CliResult.Error && res.result !is CliResult.Confirm
        }

    /** A screen's action (done, start, add, …): run it, say how it went, and draw again what is on screen. */
    suspend fun act(from: Entry?, args: List<String>, answers: Answers = Answers(), again: Boolean = false): CliResponse? {
        if (!again) remember(previewLine(args))
        return try {
            val res = tw.run(args = args, answers = answers)
            val r = res.result
            // What the command printed besides (a dependency reminder) and what a hook said go with the outcome, in the same
            // message, a line each; a warning among them makes it one.
            val said = if (res.feedback.isNotEmpty()) "\n${hookText(res.feedback)}" else ""
            val bad = saidBad(res.feedback)
            when (r) {
                is CliResult.Error -> notify(r.value.message + said, bad = true)
                is CliResult.Changed -> notify(r.value.message + said, bad = bad)
                is CliResult.Text -> notify(r.value.lines.joinToString(" ") + said)
                is CliResult.Confirm -> {
                    // Ask, then repeat the command with the answer. A screen's action touches one task, so this is one
                    // question; a longer list (rare) is answered as a whole.
                    val q = r.value
                    if (q.ask == "plain") {
                        if (!answers.confirmed && confirmAsk(q.message)) return act(from, args, answers.copy(confirmed = true), true)
                    } else {
                        val keys = q.items.map { it.key }
                        // With what `task` prints before it (the dependency reminder).
                        val question = confirmText(q)
                        if (confirmAsk(question)) {
                            return act(from, args, if (q.ask == "permission") answers.copy(approved = keys) else answers.copy(extras = keys), true)
                        }
                        // A follow-up can be declined while the change itself still goes ahead.
                        if (q.ask == "extras" && confirmAsk("Go ahead with the change without that?")) {
                            return act(from, args, answers.copy(extras = emptyList()), true)
                        }
                    }
                    notify("Nothing was changed.")
                }
                else -> Unit
            }
            if (res.wrote) {
                written()
                sync.pushSoon()
                listOfNotNull(from, live).distinct().forEach { refresh(it) }
            }
            res
        } catch (err: Exception) {
            notify(err.message ?: err.toString(), bad = true)
            null
        }
    }

    /** An import of a file of tasks: without [apply] it only reports what would happen; with it the tasks are written. */
    suspend fun importTasks(text: String, apply: Boolean): JsonObject {
        val report = tw.import(text, apply)
        if (apply) {
            written()
            sync.pushSoon()
        }
        return report
    }

    /** The first screen of the Tasks view needs the live table: run it again after a settings or sync change. */
    fun redrawLive() {
        live?.let { e -> scope.launch { exec(e) } }
    }

    // What was fetched, kept until the tasks change, so moving along a row of ids asks once each (lookup.ts).
    private val taskCache = mutableMapOf<String, CompletableDeferred<Row?>>()
    private var cachedRev = -1

    /** One of the settings routes (`/api/settings`, `/api/config/taskrc`, …): status and body; a failure's own words are thrown. */
    suspend fun request(method: String, path: String, body: String = ""): String {
        val (status, text) = tw.request(method, path, body)
        if (status !in 200..299) {
            val why = try {
                engineJson.parseToJsonElement(text).jsonObject["error"]?.jsonPrimitive?.content
            } catch (e: Exception) {
                null
            }
            throw EngineError(why ?: "Server error ($status).", status)
        }
        return text
    }

    // ---- The connection, for Settings

    /** Whether this device is connected to a bucket. */
    val connected: Boolean get() = connectionVersion >= 0 && vault.connection() != null

    private var connectionVersion by mutableStateOf(0)

    /** Which of the settings and the hooks are kept in step with the bucket's. */
    var syncOptions: SyncOptions
        get() {
            connectionVersion
            return vault.syncOptions
        }
        set(value) {
            vault.syncOptions = value
            connectionVersion++
        }

    /** Stop syncing: the tasks stay on this device, and the bucket keeps what it has. */
    fun disconnect() {
        vault.clearConnection()
        vault.localOnly = true
        connectionVersion++
    }

    /** One task by uuid, or null when it is gone or the request failed. Asked for only when someone wants to see it. */
    suspend fun fetchTask(uuid: String): Row? {
        if (cachedRev != rev) {
            taskCache.clear()
            cachedRev = rev
        }
        val pending = taskCache.getOrPut(uuid) {
            CompletableDeferred<Row?>().also { d ->
                scope.launch {
                    d.complete(
                        try {
                            (tw.run(args = listOf(uuid, "info")).result as? CliResult.Info)?.value?.tasks?.firstOrNull()
                        } catch (e: Exception) {
                            null
                        },
                    )
                }
            }
        }
        return pending.await()
    }

    /** A command as the engine answers it, whatever it is (a question, an error): for a screen that handles those itself. */
    suspend fun call(args: List<String>, answers: Answers = Answers()): CliResponse = tw.run(args = args, answers = answers)

    /** Close the task editor; a review waiting on it (the Edit choice) carries on. */
    fun closeEditor() {
        editing = null
        if (review.phase == ReviewPhase.Editing) go { review.editClosed() }
    }

    /** What a command answers, for a screen that asks and reads (a task's history, its instances): errors are thrown. */
    suspend fun query(args: List<String>): CliResult {
        val result = tw.run(args = args).result
        if (result is CliResult.Error) throw EngineError(result.value.message)
        return result
    }

    /** The task, by its uuid prefix of at least 8 characters (what a widget tap or a link carries). */
    suspend fun openFromPrefix(prefix: String) {
        // Already showing it: nothing to look up.
        detail?.uuid?.let { if (it.startsWith(prefix) || it.replace("-", "").startsWith(prefix)) return }
        val found = try {
            ((tw.run(args = listOf(prefixFilter(prefix), "uuids")).result as? CliResult.Text)?.value?.lines ?: emptyList())
                .joinToString(" ").split(Regex("\\s+")).filter { it.isNotEmpty() }
        } catch (e: Exception) {
            notify(e.message ?: e.toString(), bad = true)
            emptyList()
        }
        if (found.size == 1) {
            detail = DetailRef(found[0], null)
        } else {
            detail = null
            notify(if (found.isNotEmpty()) "More than one task starts with $prefix." else "No task starts with $prefix.", bad = true)
        }
    }

}
