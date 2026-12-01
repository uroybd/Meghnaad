package me.utsob.meghnaad.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp

/**
 * A UDA's value that is one of its choices (spec 0034; web ChoicePill.svelte): a pill in the value's own colour, the same wherever it is
 * shown; grey for a value not among the choices. [label]: what it says, when a transformation changed the value's words (the
 * colour still follows the value).
 */
@Composable
fun ChoicePill(store: Store, name: String, value: String, choice: Int, label: String? = null) {
    val colors = MaterialTheme.colorScheme
    val hue = choiceColor(baseColumn(name), value, choice, store.config?.colors ?: emptyMap(), extras.dark, colors.background)
    Pill(
        label ?: value,
        height = 21.dp,
        background = hue?.copy(alpha = 0.16f) ?: colors.surfaceVariant,
        color = if (hue != null) colors.onSurface else colors.onSurfaceVariant,
        border = BorderStroke(1.dp, hue?.copy(alpha = 0.45f) ?: colors.outlineVariant),
    )
}

/**
 * A table's pill, drawn from the engine's look (spec 0042): the taskrc's colour for its value, else its place's, grey
 * for a value not among the choices. [label] is what it says when a transformation changed the value's words.
 */
@Composable
fun ChoicePill(value: String, label: String?, look: CellLook?) {
    val colors = MaterialTheme.colorScheme
    val hue = pillColor(look, extras.dark, colors.background)
    Pill(
        label ?: value,
        height = 21.dp,
        background = hue?.copy(alpha = 0.16f) ?: colors.surfaceVariant,
        color = if (hue != null) colors.onSurface else colors.onSurfaceVariant,
        border = BorderStroke(1.dp, hue?.copy(alpha = 0.45f) ?: colors.outlineVariant),
    )
}
