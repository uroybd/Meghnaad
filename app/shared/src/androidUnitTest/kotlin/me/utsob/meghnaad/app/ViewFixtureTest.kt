package me.utsob.meghnaad.app

import androidx.compose.ui.graphics.Color
import java.io.File
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

// Spec 0042's shared fixture (`crates/tc-core/tests/fixtures/view/`, described there) through the phone's table code:
// its settings reader, its context and `formatTable` must make the cells the engine's test checked in, every role
// among them is one the phone draws, and the table's drawing works out no colour or pill hue of its own.
class ViewFixtureTest {
    private val dir = generateSequence(File("").absoluteFile) { it.parentFile }
        .map { File(it, "crates/tc-core/tests/fixtures/view") }
        .first { it.exists() }

    private fun json(name: String) = engineJson.parseToJsonElement(File(dir, name).readText()).jsonObject
    private val expected = json("expected.json")
    private val view = json("view.json")
    private val table = engineJson.decodeFromJsonElement(Table.serializer(), expected["table"]!!)

    /** Whether [role] is an instance of [pattern] (`uda.<name>.<value>` is `uda.size.L`). */
    private fun instance(role: String, pattern: String): Boolean {
        val r = role.split('.')
        val p = pattern.split('.')
        return r.size == p.size && r.zip(p).all { (w, q) ->
            when {
                q == "<n>" -> w.toIntOrNull() != null
                q.startsWith("<") -> w.isNotEmpty()
                else -> w == q
            }
        }
    }

    @Test
    fun theFixtureIsMadeIntoTheEnginesCells() {
        val settings = parseSettings(File(dir, "settings.json").readText())
        val matches = view["matches"]!!.jsonObject.mapValues { (_, v) -> v.jsonArray.map { it.jsonPrimitive.content } }
        val tz = view["tz"]!!.jsonPrimitive.long.toInt()
        val ctx = Ctx(
            now = view["now"]!!.jsonPrimitive.long,
            tz = tz,
            offsetAt = { tz },
            transformations = settings.appearance.transformations.map { r ->
                r.condition?.let { r.copy(tasks = matches[it].orEmpty()) } ?: r
            },
            idFallback = settings.appearance.idFallback,
            config = engineJson.decodeFromJsonElement(ConfigBody.serializer(), expected["config"]!!),
            report = view["report"]!!.jsonPrimitive.content,
        )
        val columns = engineJson.decodeFromJsonElement(ListSerializer(Column.serializer()), expected["columns"]!!)
        val rows = engineJson.decodeFromJsonElement(ListSerializer(Row.serializer()), expected["rows"]!!)
        val made = formatTable(columns, rows, ctx)
        assertEquals(table.cells, made.cells)
        assertEquals(table.empty, made.empty)
    }

    @Test
    fun everyRoleIsDrawnAndEveryRoleTheEngineGives() {
        val engine = callHelper("cell_roles").jsonArray.map { it.jsonPrimitive.content }
        assertEquals(engine.sorted(), CELL_ROLES.keys.sorted())
        val page = Color.White
        for (c in table.cells.flatten()) {
            for (role in c.look?.roles.orEmpty()) assertTrue(CELL_ROLES.keys.any { instance(role, it) }, role)
            // A pill is in its own colour, grey for a value not among the choices.
            when (val place = c.look.pillPlace()) {
                null -> {}
                -1 -> assertNull(pillColor(c.look, false, page), c.text)
                else -> assertNotNull(pillColor(c.look, false, page), "${c.text} at $place")
            }
        }
    }

    @Test
    fun theTablesDrawingWorksOutNoColourOfItsOwn() {
        val src = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "app/shared/src/commonMain/kotlin/me/utsob/meghnaad/app") }
            .first { it.exists() }
        for (file in listOf("ReportTable.kt", "TaskCard.kt")) {
            // The one left: a card's priority ribbon, which spec 0042's step 4 takes from the engine.
            val code = File(src, file).readText().replace(Regex("""val stripe = row\.priority\?\.let \{.*?\n {4}\}""", RegexOption.DOT_MATCHES_ALL), "")
            for (word in listOf("config?.colors", "choiceColor", "choiceOf", "valueColors", "dateformat")) {
                assertFalse(word in code, "$file uses $word")
            }
        }
    }
}
