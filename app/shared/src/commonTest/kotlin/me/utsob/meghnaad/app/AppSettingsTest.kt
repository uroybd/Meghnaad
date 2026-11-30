package me.utsob.meghnaad.app

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AppSettingsTest {
    @Test
    fun readsTheTaskCommands() {
        val p = parseSettings(
            """{ "taskCommands": [ { "name": "fail", "command": "done outcome:fail", "icon": "circle-x" }, { "name": "late", "command": " +OVERDUE list " } ] }""",
        )
        assertEquals(emptyList(), p.errors)
        assertEquals(listOf(TaskCommand("fail", "done outcome:fail", "circle-x"), TaskCommand("late", "+OVERDUE list")), p.commands)
    }

    @Test
    fun takesNothingOrAnObjectWithNoCommandsAsNoCommands() {
        for (t in listOf("", "  \n", "{}", """{ "other": 1 }""")) {
            val p = parseSettings(t)
            assertEquals(emptyList(), p.commands, t)
            assertEquals(emptyList(), p.errors, t)
        }
    }

    @Test
    fun saysWhatIsWrongAndKeepsWhatIsRight() {
        val p = parseSettings(
            """{"taskCommands":[
              {"name":"ok","command":"done"},
              {"name":"two words","command":"done"},
              {"name":"a:b","command":"done"},
              {"name":"12","command":"done"},
              {"name":"nocmd"},
              {"name":"badicon","command":"done","icon":"Circle X"},
              {"name":"ok","command":"stop"},
              "text",
              {"command":"done"}
            ]}""",
        )
        assertEquals(listOf(TaskCommand("ok", "done")), p.commands)
        assertEquals(8, p.errors.size)
        val all = p.errors.joinToString("\n")
        assertTrue(Regex("two words.*one word").containsMatchIn(all))
        assertTrue("needs a command" in all)
        assertTrue("Lucide icon name" in all)
        assertTrue("already a command named ok" in all)
    }

    @Test
    fun refusesWhatIsNotAJsonObject() {
        assertTrue(parseSettings("{ taskCommands: [] }").errors[0].startsWith("Not valid JSON"))
        assertTrue("must be a JSON object" in parseSettings("[]").errors[0])
        assertTrue("must be a list" in parseSettings("""{ "taskCommands": 3 }""").errors[0])
    }

    @Test
    fun aCommandsLabelIsReadSavedAndShownAndWithoutOneTheNameIsMadeWords() {
        val p = parseSettings(
            """{ "taskCommands": [ { "name": "kanban_next", "command": "modify +next", "label": "Move to next column" }, { "name": "follow-up.later", "command": "wait:tomorrow" }, { "name": "odd", "command": "done", "label": 3 } ] }""",
        )
        assertEquals(TaskCommand("kanban_next", "modify +next", label = "Move to next column"), p.commands[0])
        assertEquals(listOf("Move to next column", "Follow up later", "Odd"), p.commands.map(::commandLabel))
        // A label that isn't text is said, and the command is kept without it (appsettings.test.ts).
        assertEquals(listOf("taskCommands[2] (odd): label must be text"), p.errors)
        assertEquals(TaskCommand("odd", "done"), p.commands[2])
        assertEquals("Kanban next", commandLabel(TaskCommand("kanban__next", "", label = "  ")))
        val back = Json.parseToJsonElement(serializeSettings(p.raw, p.commands)).jsonObject
        assertEquals(
            """[{"name":"kanban_next","command":"modify +next","label":"Move to next column"},{"name":"follow-up.later","command":"wait:tomorrow"},{"name":"odd","command":"done","label":3}]""",
            back["taskCommands"].toString(),
        ) // the label it couldn't use is kept in the file as it was, as the merge keeps what it can't read
    }

    @Test
    fun aCommandsNameCantBeACommandAlreadyButItsLabelCanSayIt() {
        for (n in listOf("review", "modify", "_get", "burndown.daily", "next", "clear")) assertTrue(nameProblem(n)!!.contains("is a command already"), n)
        assertEquals("‘review’ is a command already: give it another name (its label can still say “Review”)", nameProblem("review"))
        assertEquals("‘sync’ runs the command synchronize: give it another name (its label can still say “Sync”)", nameProblem("sync"))
        assertTrue(nameProblem("rev")!!.contains("runs the command review"))
        for (n in listOf("inreview", "inprogress", "pending", "fail", "standup")) assertNull(nameProblem(n), n)
        // The taskrc's own reports, when the settings panel has them (appsettings.test.ts).
        assertTrue(nameProblem("standup", ConfigBody(reports = mapOf("standup" to ReportCfg())))!!.contains("is a command already"))
        val p = parseSettings("""{ "taskCommands": [ { "name": "review", "command": "modify +r", "label": "Review" } ] }""")
        assertEquals(emptyList(), p.commands)
        assertEquals(listOf("taskCommands[0] (review): ‘review’ is a command already: give it another name (its label can still say “Review”)"), p.errors)
    }

    @Test
    fun writesTheCommandsAndKeepsEveryOtherKey() {
        val p = parseSettings("""{ "future": { "a": 1 }, "taskCommands": [ { "name": "x", "command": "done" } ] }""")
        val text = serializeSettings(p.raw, listOf(TaskCommand("fail", "done outcome:fail", "circle-x")))
        val back = Json.parseToJsonElement(text).jsonObject
        assertEquals("""{"a":1}""", back["future"].toString())
        assertEquals("""[{"name":"fail","command":"done outcome:fail","icon":"circle-x"}]""", back["taskCommands"].toString())
        assertTrue(text.endsWith("}\n"))
        assertTrue("\n  \"future\"" in text) // two spaces, as the web writes it
    }

    @Test
    fun leavesTheKeyOutWhenThereAreNoneKeepsWhatItCouldNotReadAndReadsBackWhatItWrote() {
        assertEquals(JsonObject(emptyMap()), Json.parseToJsonElement(serializeSettings(parseSettings("""{"taskCommands":[{"name":"a","command":"b"}]}""").raw, emptyList())))
        assertEquals(Json.parseToJsonElement("""{"taskCommands":[{}]}"""), Json.parseToJsonElement(serializeSettings(parseSettings("""{"taskCommands":[{}]}""").raw, emptyList())))
        val cmds = listOf(TaskCommand("a", "b c"))
        assertEquals(cmds, parseSettings(serializeSettings(JsonObject(emptyMap()), cmds)).commands)
    }

    @Test
    fun acceptsAWordAndRefusesWhatCouldBeAFilter() {
        for (n in listOf("fail", "done2", "my_cmd", "x.y")) assertNull(nameProblem(n), n)
        for (n in listOf("", "a b", "+x", "-x", "a:b", "a=b", "5", "1,2", "/x", "task", "--")) assertNotNull(nameProblem(n), n)
    }

    @Test
    fun aCommandMayBeSeveralCommandsAndOneWithNothingOnASideOfAnOperatorIsReportedAndLeftOut() {
        val p = parseSettings("""{ "taskCommands": [ { "name": "wrap", "command": "done && modify +failed" }, { "name": "bad", "command": "done &&" } ] }""")
        assertEquals(listOf(TaskCommand("wrap", "done && modify +failed")), p.commands)
        assertEquals(listOf("taskCommands[1] (bad): Nothing after ‘&&’."), p.errors)
        assertNull(commandProblem("done ; modify +x"))
        assertEquals("Nothing before ‘||’.", commandProblem("|| done"))
        assertEquals("needs a command", commandProblem("  "))
    }

    @Test
    fun boardsAndTheHomePageAreReadWithTheRestOfTheFile() {
        val board = """{"id":"week","name":"Week","sections":[{"id":"s","type":"number","x":0,"y":0,"w":3,"h":2}]}"""
        val p = parseSettings("""{"boards":[$board,{"id":"Bad Id","name":"x"}],"homepage":{"board":"week"},"taskCommands":[{"name":"fail","command":"done"}]}""")
        assertEquals(listOf("week"), p.boards.map { it.id })
        // The boards' problems are kept apart from the commands'.
        assertEquals(1, p.boardErrors.size)
        assertEquals(emptyList(), p.errors)
        assertEquals(Homepage(board = "week"), p.homepage)
        assertEquals(listOf("fail"), p.commands.map { it.name })
        assertEquals(emptyList(), parseSettings("{}").boards)
    }

    @Test
    fun aHomePageIsAReportABoardOrAKanbanOneOfThem() {
        fun home(json: String) = parseHomepage(Json.parseToJsonElement(json))
        assertEquals(Homepage(report = "list"), home("""{"report":" list "}"""))
        assertEquals(Homepage(board = "week"), home("""{"board":"week"}"""))
        assertEquals(Homepage(kanban = "work"), home("""{"kanban":"work"}"""))
        assertEquals("""{"kanban":"work"}""", homepageJson(Homepage(kanban = "work")).toString())
        for (bad in listOf("""{}""", """{"report":""}""", """{"report":3}""", """{"report":"a","board":"b"}""", """{"kanban":"a","board":"b"}""", """{"kanban":" "}""", """{"report":"a","x":1}""", "\"next\"", "null")) {
            assertNull(home(bad), bad)
        }
    }

    @Test
    fun boardsAndTheHomePageAreSavedBesideTheOtherKeysAndSurviveSavingTheCommands() {
        val raw = parseSettings("""{"taskCommands":[{"name":"fail","command":"done"}],"other":1,"homepage":{"report":"list"}}""").raw
        val board = Board("week", "Week", sections = emptyList())
        // The home page is left as it was unless asked.
        val kept = Json.parseToJsonElement(serializeBoards(raw, listOf(board))) as kotlinx.serialization.json.JsonObject
        assertEquals(setOf("taskCommands", "other", "homepage", "boardsVersion", "boards"), kept.keys)
        // Or moved with a board whose slug changed, or taken out.
        val moved = Json.parseToJsonElement(serializeBoards(raw, listOf(board), Homepage(board = "weekly"), setHomepage = true)).toString()
        assertTrue("\"board\":\"weekly\"" in moved.replace(" ", ""), moved)
        val none = Json.parseToJsonElement(serializeBoards(raw, emptyList(), null, setHomepage = true)) as kotlinx.serialization.json.JsonObject
        assertEquals(setOf("taskCommands", "other"), none.keys)

        val home = Json.parseToJsonElement(serializeHomepage(raw, Homepage(board = "week"))) as kotlinx.serialization.json.JsonObject
        assertEquals(setOf("taskCommands", "other", "homepage"), home.keys)
        val cmds = Json.parseToJsonElement(serializeSettings(parseSettings(serializeBoards(raw, listOf(board))).raw, emptyList())) as kotlinx.serialization.json.JsonObject
        assertTrue("boards" in cmds.keys && "homepage" in cmds.keys, cmds.keys.toString())
    }

    @Test
    fun readsTheUdasShownAsProgressBarsWithADefaultRange() {
        val p = parseSettings("""{ "appearance": { "progress": { "progress": { "min": 0, "max": 10 }, "done": {}, "pct": { "max": 1.5 } } } }""")
        assertEquals(emptyList(), p.appearanceErrors)
        assertEquals(
            mapOf("progress" to Progress(0.0, 10.0), "done" to Progress(0.0, 100.0), "pct" to Progress(0.0, 1.5)),
            p.appearance.progress,
        )
    }

    @Test
    fun saysWhatIsWrongWithAnAppearanceAndKeepsWhatIsRight() {
        val p = parseSettings(
            """{ "appearance": { "progress": { "ok": { "min": 1, "max": 2 }, "flat": { "min": 5, "max": 5 }, "backwards": { "min": 9, "max": 1 }, "text": { "max": "9" }, "no": 3 } } }""",
        )
        assertEquals(listOf("ok"), p.appearance.progress.keys.toList())
        assertEquals(4, p.appearanceErrors.size)
        assertTrue(p.appearanceErrors.any { "flat: min must be less than max" in it })
        assertEquals(1, parseSettings("""{ "appearance": [] }""").appearanceErrors.size)
    }

    @Test
    fun savesTheAppearanceWithoutTouchingTheRestAndLeavesTheKeyOutWhenEmpty() {
        val raw = Json.parseToJsonElement("""{ "homepage": { "report": "list" }, "keep": 1 }""").jsonObject
        val text = serializeAppearance(raw, Appearance(mapOf("progress" to Progress(0.0, 100.0), "pct" to Progress(0.0, 1.5))))
        assertTrue("\"max\": 100\n" in text || "\"max\": 100," in text || "\"max\": 100 " in text, text)
        val back = parseSettings(text)
        assertEquals(mapOf("progress" to Progress(0.0, 100.0), "pct" to Progress(0.0, 1.5)), back.appearance.progress)
        assertEquals(Homepage(report = "list"), back.homepage)
        assertTrue("keep" in back.raw)
        assertTrue("appearance" !in parseSettings(serializeAppearance(back.raw, Appearance())).raw)
    }

    @Test
    fun readsTheTransformationsInOrderKeepsABadPatternForTheEngineAndSavesThem() {
        val jira = Transformation("\\b(BOR-\\d+)\\b", "[\$1](https://j.example/\$1)", listOf("description"))
        val p = parseSettings(
            """{ "appearance": { "transformations": [
                { "match": "\\b(BOR-\\d+)\\b", "replace": "[$1](https://j.example/$1)", "fields": ["description"] },
                { "match": "(", "fields": ["jira"] }, { "match": "x" }, "nope", { "match": 1, "fields": [] } ] } }""",
        )
        assertEquals(listOf(jira, Transformation("(", "", listOf("jira"))), p.appearance.transformations)
        assertEquals(
            listOf(
                "appearance.transformations[2]: fields must be a list of field names",
                "appearance.transformations[3]: must be { \"match\": \"…\", \"replace\": \"…\", \"fields\": [ … ] }",
                "appearance.transformations[4]: must be { \"match\": \"…\", \"replace\": \"…\", \"fields\": [ … ] }",
            ),
            p.appearanceErrors,
        )
        assertEquals(1, parseSettings("""{ "appearance": { "transformations": {} } }""").appearanceErrors.size)
        val text = serializeAppearance(JsonObject(emptyMap()), Appearance(transformations = listOf(jira)))
        assertEquals(listOf(jira), parseSettings(text).appearance.transformations)
        assertTrue("progress" !in text)
    }

    @Test
    fun readsEachKindOfTransformationWithOnlyTheKeysItUses() {
        val p = parseSettings(
            """{ "appearance": { "transformations": [
                { "kind": "case", "from": "snake", "to": "title", "match": "x", "fields": ["jira"] },
                { "kind": "truncate", "length": 20, "fields": ["description"] },
                { "kind": "affix", "prefix": "> ", "fields": ["annotations"], "condition": " +work " },
                { "kind": "regex", "match": "a", "replace": "b", "fields": ["description"] },
                { "kind": "truncate", "length": "long", "fields": ["description"] },
                { "kind": "case", "to": 3, "fields": ["description"] } ] } }""",
        )
        val kept = listOf(
            Transformation(fields = listOf("jira"), kind = "case", from = "snake", to = "title"),
            Transformation(fields = listOf("description"), kind = "truncate", length = 20),
            Transformation(fields = listOf("annotations"), condition = "+work", kind = "affix", prefix = "> ", suffix = ""),
            Transformation("a", "b", listOf("description")),
        )
        assertEquals(kept, p.appearance.transformations)
        assertEquals(
            listOf(
                "appearance.transformations[4]: length must be a whole number",
                "appearance.transformations[5]: kind, from, to, prefix and suffix must be text",
            ),
            p.appearanceErrors,
        )
        val text = serializeAppearance(JsonObject(emptyMap()), Appearance(transformations = kept))
        assertEquals(setOf("kind", "from", "to", "fields"), transformationsJson(kept.take(1)).first().jsonObject.keys)
        assertEquals(kept, parseSettings(text).appearance.transformations)
    }

    @Test
    fun aTransformationsConditionIsReadTrimmedAndSavedAndAnEmptyOneIsNone() {
        val p = parseSettings(
            """{ "appearance": { "transformations": [
                { "match": "x", "replace": "y", "fields": ["description"], "condition": " project:FUL " },
                { "match": "x", "replace": "y", "fields": ["description"], "condition": "  " },
                { "match": "x", "replace": "y", "fields": ["description"], "condition": 3 } ] } }""",
        )
        val rule = Transformation("x", "y", listOf("description"))
        assertEquals(listOf(rule.copy(condition = "project:FUL"), rule), p.appearance.transformations)
        assertEquals(listOf("appearance.transformations[2]: condition must be a Taskwarrior filter, as text"), p.appearanceErrors)
        val text = serializeAppearance(JsonObject(emptyMap()), p.appearance)
        assertTrue("\"condition\": \"project:FUL\"" in text || "\"condition\":\"project:FUL\"" in text, text)
        assertEquals(p.appearance.transformations, parseSettings(text).appearance.transformations)
    }

    @Test
    fun aBarFillsFromEmptyAtTheMinToFullAtTheMax() {
        val r = Progress(0.0, 50.0)
        assertEquals(0.5f, r.fraction(25.0))
        assertEquals(0f, r.fraction(-5.0))
        assertEquals(1f, r.fraction(80.0))
        assertEquals(0f, r.fraction(Double.NaN))
    }

    @Test
    fun cardIconsAreReadAndSavedWithTheRestOfTheAppearance() {
        assertEquals(false, parseSettings("{}").appearance.cardIcons)
        assertEquals(true, parseSettings("""{"appearance":{"cardIcons":true}}""").appearance.cardIcons)
        assertEquals(listOf("appearance.cardIcons must be true or false"), parseSettings("""{"appearance":{"cardIcons":"yes"}}""").appearanceErrors)
        val on = serializeAppearance(parseSettings("{}").raw, Appearance(cardIcons = true))
        assertEquals(Json.parseToJsonElement("""{"appearance":{"cardIcons":true}}"""), Json.parseToJsonElement(on))
    }

    @Test
    fun udaIconsAreReadAndSavedWithTheRestOfTheAppearance() {
        val read = parseSettings("""{"appearance":{"udaIcons":{"vcs":"git-branch","bad":"Not One","n":3}}}""")
        assertEquals(mapOf("vcs" to "git-branch"), read.appearance.udaIcons)
        assertEquals(
            listOf("appearance.udaIcons.bad: must be a Lucide icon name such as \"gauge\"", "appearance.udaIcons.n: must be a Lucide icon name such as \"gauge\""),
            read.appearanceErrors,
        )
        val saved = serializeAppearance(parseSettings("{}").raw, Appearance(udaIcons = mapOf("vcs" to "git-merge")))
        assertEquals(Json.parseToJsonElement("""{"appearance":{"udaIcons":{"vcs":"git-merge"}}}"""), Json.parseToJsonElement(saved))
    }

    @Test
    fun theIdFallbackIsReadAndSavedWithTheRestOfTheAppearance() {
        assertEquals(false, parseSettings("{}").appearance.idFallback)
        assertEquals(true, parseSettings("""{"appearance":{"idFallback":true}}""").appearance.idFallback)
        assertEquals(listOf("appearance.idFallback must be true or false"), parseSettings("""{"appearance":{"idFallback":"yes"}}""").appearanceErrors)
        val raw = parseSettings("""{"appearance":{"progress":{"done":{"min":0,"max":10}},"mine":1},"other":2}""").raw
        val on = Json.parseToJsonElement(serializeAppearance(raw, parseSettings(raw.toString()).appearance.copy(idFallback = true))).jsonObject
        assertEquals(Json.parseToJsonElement("""{"appearance":{"progress":{"done":{"min":0,"max":10}},"mine":1,"idFallback":true},"other":2}"""), on)
        val off = Json.parseToJsonElement(serializeAppearance(on, parseSettings(on.toString()).appearance.copy(idFallback = false)))
        assertEquals(raw, off)
    }

    @Test
    fun readsAnIconForEachAliasAndSaysWhatItCannotUse() {
        val p = parseSettings("""{ "aliasIcons": { "rem": "bell", "bad": "Not An Icon", "n": 3 } }""")
        assertEquals(mapOf("rem" to "bell"), p.aliasIcons)
        assertEquals(
            listOf("aliasIcons.bad: must be a Lucide icon name such as \"bell\"", "aliasIcons.n: must be a Lucide icon name such as \"bell\""),
            p.errors,
        )
        val notObject = "aliasIcons must be an object: { \"<alias>\": \"<icon>\" }"
        assertEquals(listOf(notObject), parseSettings("""{ "aliasIcons": [] }""").errors)
        assertEquals(listOf(notObject), lintSettings("""{ "aliasIcons": [] }""").errors)
    }

    @Test
    fun savesAliasIconsAsGivenKeepingOneItCouldNotReadAndEverythingElse() {
        val raw = Json.parseToJsonElement("""{ "aliasIcons": { "rem": "bell", "bad": 7, "gone": "x" }, "taskCommands": [ { "name": "a", "command": "b" } ] }""").jsonObject
        val cmds = listOf(TaskCommand("a", "b"))
        assertEquals(
            Json.parseToJsonElement("""{ "aliasIcons": { "rem": "alarm-clock", "bad": 7, "gone": "x" }, "taskCommands": [ { "name": "a", "command": "b" } ] }"""),
            Json.parseToJsonElement(serializeSettings(raw, cmds, mapOf("rem" to "alarm-clock", "gone" to "x"))),
        )
        // Without icons given, the saved ones stay as they are.
        assertEquals(raw["aliasIcons"], Json.parseToJsonElement(serializeSettings(raw, emptyList())).jsonObject["aliasIcons"])
        // The last one taken out: the section goes.
        val one = Json.parseToJsonElement("""{ "aliasIcons": { "rem": "bell" } }""").jsonObject
        assertEquals(JsonObject(emptyMap()), Json.parseToJsonElement(serializeSettings(one, emptyList(), emptyMap())))
    }

    @Test
    fun aDevicesNullHomepageIsNextNotAnError() {
        assertEquals(emptyList(), lintSettings("""{ "homepage": null }""").errors)
        assertEquals(listOf("homepage must be an object"), lintSettings("""{ "homepage": "next" }""").errors)
    }
}
