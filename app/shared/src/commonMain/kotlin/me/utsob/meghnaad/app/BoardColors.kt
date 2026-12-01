package me.utsob.meghnaad.app

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import kotlin.math.pow

// The colours of a chart's series (web/src/lib/colors.ts, `chartColor`): a Taskwarrior colour name (`red`, `bright blue`), drawn
// in the app's own palette so it follows a light and a dark page, or a `#rrggbb` value. A series that names none takes the
// palette's blue, red, green, yellow, magenta and cyan in turn.

private val BASIC = listOf("black", "red", "green", "yellow", "blue", "magenta", "cyan", "white")

/** The names a series may use: the basic colours and their bright forms, not black and white, which would vanish on one page. */
val CHART_COLOR_NAMES: List<String> = BASIC.subList(1, 7) + BASIC.subList(1, 7).map { "bright $it" }

private val DEFAULT_SERIES = listOf("blue", "red", "green", "yellow", "magenta", "cyan", "bright blue", "bright red", "bright green")

/** The page's colour for a basic colour name (`red`, `bright blue`), or null for what is not one. */
fun namedColor(name: String, dark: Boolean): Color? {
    val n = name.trim().lowercase()
    val bright = n.startsWith("bright ")
    val i = BASIC.indexOf(if (bright) n.removePrefix("bright ") else n)
    return if (i < 0) null else paletteColor(i + if (bright) 8 else 0, dark)
}

/** `#rgb`, `#rrggbb` or `#rrggbbaa`, or null. */
fun hexColor(text: String): Color? {
    val h = text.removePrefix("#")
    if (!text.startsWith("#") || h.any { it !in "0123456789abcdefABCDEF" }) return null
    val full = when (h.length) {
        3 -> h.map { "$it$it" }.joinToString("")
        6, 8 -> h
        else -> return null
    }
    val rgb = full.take(6).toLong(16)
    val alpha = if (full.length == 8) full.takeLast(2).toInt(16) else 255
    return Color((alpha.toLong() shl 24) or rgb)
}

/** A chart colour as the app draws it: a name through the palette, a `#hex` as it is; null for neither. */
fun chartColor(color: String?, dark: Boolean): Color? =
    color?.takeIf { it.isNotBlank() }?.let { if (it.startsWith("#")) hexColor(it) else namedColor(it, dark) }

/** The colour the series (or slice) at [i] has when it names none. */
fun defaultSeriesColor(i: Int, dark: Boolean): Color = namedColor(DEFAULT_SERIES[i % DEFAULT_SERIES.size], dark) ?: Color.Gray

/** The default colour's name, for a picker to say which one it is. */
fun defaultSeriesName(i: Int): String = DEFAULT_SERIES[i % DEFAULT_SERIES.size]

private fun luminance(c: Color): Double {
    fun lin(v: Float): Double = v.toDouble().let { if (it <= 0.03928) it / 12.92 else ((it + 0.055) / 1.055).pow(2.4) }
    return 0.2126 * lin(c.red) + 0.7152 * lin(c.green) + 0.0722 * lin(c.blue)
}

/** The contrast between two colours, 1 (the same) to 21 (black on white). */
fun contrast(a: Color, b: Color): Double {
    val (x, y) = listOf(luminance(a), luminance(b)).sortedDescending()
    return (x + 0.05) / (y + 0.05)
}

/** [fg] moved toward black or white, whichever stands out more on [bg], until it shows at [min] (web/src/lib/colors.ts, `readable`). */
fun readableOn(fg: Color, bg: Color, min: Double): Color {
    if (contrast(fg, bg) >= min) return fg
    val target = if (contrast(Color.Black, bg) >= contrast(Color.White, bg)) Color.Black else Color.White
    for (step in 9 downTo 0) {
        val c = lerp(target, fg, step / 10f)
        if (contrast(c, bg) >= min) return c
    }
    return target
}

/**
 * The colour each value of a chart grouped by a UDA has in the taskrc (`color.uda.<name>.<value>`, `none` for a task with no value), by
 * position in [labels]; null for a value with no colour of its own, which keeps the chart's. A style with no text colour is its
 * background's; one too faint to show on [page] is moved toward readable (web/src/lib/colors.ts, `valueColors`).
 */
fun valueColors(field: String?, labels: List<ChartLabel>, colors: Map<String, Resolved>, dark: Boolean, page: Color): List<Color?> =
    labels.map { l ->
        val style = field?.let { colors["uda.$it.${l.key.ifEmpty { "none" }}"] } ?: return@map null
        hueOf(style, dark, page)
    }

/**
 * A taskrc colour as the one hue a value takes (a pill, a chart's series; colors.ts `hueOf`): its foreground, else its
 * background, the background when it is inverse; made readable on [page]. Null for no colour.
 */
fun hueOf(style: Resolved, dark: Boolean, page: Color): Color? {
    val index = (if (style.inverse) style.bg ?: style.fg else style.fg ?: style.bg) ?: return null
    return readableOn(paletteColor(index, dark), page, 1.8)
}

/**
 * A pill's colour from the engine's look (spec 0042; colors.ts `pillColor`): the taskrc's colour for its value where the
 * look carries one, else the default colour of its place among the choices. Null for a value not among them, or a cell
 * that is no pill: a grey pill.
 */
fun pillColor(look: CellLook?, dark: Boolean, page: Color): Color? {
    val place = look.pillPlace() ?: return null
    if (place < 0) return null
    return look?.style?.let { hueOf(it, dark, page) } ?: defaultSeriesColor(place, dark)
}

/**
 * The colours of the series of a chart stacked by a field (BoardSection.svelte, `seriesColors`): its series are the field's values, and
 * a UDA's value has the colour the taskrc gives it, as a bar of it would; null where it has none. Nothing when it is not stacked by one.
 */
fun stackColors(section: Section, chart: BoardChart, colors: Map<String, Resolved>, dark: Boolean, page: Color): List<Color?> {
    val stack = section.stackBy ?: return emptyList()
    return valueColors(stack.field, chart.datasets.map { ChartLabel(stackKey(it.label), it.label) }, colors, dark, page)
}

/** The taskrc's colours (`uda.priority.H` and the like, as palette indexes) from the body of the engine's `/api/config` answer; none when it is not one. */
fun parseColors(body: String): Map<String, Resolved> =
    runCatching { engineJson.decodeFromString(ConfigResponse.serializer(), body).colors }.getOrDefault(emptyMap())

/** The colours mixed in the proportions of their weights; the first when none has any weight (blendColors in colors.ts). */
fun blendColors(colors: List<Color>, weights: List<Double>): Color {
    if (colors.isEmpty()) return Color.Gray
    val w = colors.indices.map { weights.getOrElse(it) { 0.0 }.coerceAtLeast(0.0) }
    val total = w.sum()
    if (total <= 0.0) return colors[0]
    fun mix(channel: (Color) -> Float) = colors.indices.sumOf { channel(colors[it]) * (w[it] / total) }.toFloat()
    return Color(mix { it.red }, mix { it.green }, mix { it.blue })
}

/**
 * The colour of a UDA's value as a pill (spec 0034; web/src/lib/colors.ts, `choiceColor`): its place among the UDA's choices ([choice],
 * from the engine's cell) picks a chart's default colour, so a value looks the same in a pill and on a chart; the taskrc's
 * `color.uda.<name>.<value>` wins. Null for a value not among the choices (`-1`): a grey pill.
 */
fun choiceColor(name: String, value: String, choice: Int, colors: Map<String, Resolved>, dark: Boolean, page: Color): Color? =
    if (choice < 0) null else valueColors(name, listOf(ChartLabel(value, value)), colors, dark, page).firstOrNull() ?: defaultSeriesColor(choice, dark)

/** Where [value] is among a UDA's choices, as the engine's cell says it (`tc_core::cells`): -1 for none of them; null for no choices or no value. */
fun choiceOf(values: List<String>, value: String): Int? = if (values.isEmpty() || value.isEmpty()) null else values.indexOf(value)
