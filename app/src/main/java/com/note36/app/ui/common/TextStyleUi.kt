package com.note36.app.ui.common

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.style.BaselineShift
import com.note36.app.data.StyleSpan
import com.note36.app.ui.theme.Palette

/** Facteur de taille associé à un cran : -2 (très petit) … 0 (normal) … +3 (très grand). */
fun sizeScaleFor(step: Int): Float = when (step.coerceIn(-2, 3)) {
    -2 -> 0.75f
    -1 -> 0.87f
    1 -> 1.25f
    2 -> 1.5f
    3 -> 1.9f
    else -> 1f
}

fun sizeLabelFor(step: Int): String = when (step.coerceIn(-2, 3)) {
    -2 -> "Très petit"
    -1 -> "Petit"
    1 -> "Grand"
    2 -> "Très grand"
    3 -> "Énorme"
    else -> "Normal"
}

/** Style Compose correspondant à une mise en forme 36Note. */
fun StyleSpan.toSpanStyle(): SpanStyle = SpanStyle(
    // Texte surligné sans couleur choisie : sombre, comme dans Word — en thème sombre, un texte
    // clair sur un surligneur vif était illisible.
    color = colorIndex?.let { Palette.accent(it) } ?: if (highlight != null) Color(0xFF1B1D21) else Color.Unspecified,
    // 1 pt = 4/3 px : une taille de 12 pt donne le corps de texte habituel de 16.
    fontSize = when {
        taillePt != null -> (taillePt * 4f / 3f * if (position != 0) 0.7f else 1f).sp
        position != 0 -> (0.7f * (if (sizeStep == 0) 1f else sizeScaleFor(sizeStep))).em
        sizeStep == 0 -> TextUnit.Unspecified
        else -> sizeScaleFor(sizeStep).em
    },
    baselineShift = when (position) {
        1 -> BaselineShift.Superscript
        -1 -> BaselineShift.Subscript
        else -> null
    },
    // Surligneur franc (1.17) : à 45 %, il devenait terne, voire invisible, sur fond sombre.
    background = highlight?.let { Palette.accent(it).copy(alpha = 0.85f) } ?: Color.Unspecified,
    fontWeight = if (bold) FontWeight.Bold else null,
    fontStyle = if (italic) FontStyle.Italic else null,
    textDecoration = when {
        underline && strike -> TextDecoration.combine(listOf(TextDecoration.Underline, TextDecoration.LineThrough))
        underline -> TextDecoration.Underline
        strike -> TextDecoration.LineThrough
        else -> null
    }
)

/** Applique les mises en forme à un texte, sans en changer la longueur. */
fun applySpans(text: String, spans: List<StyleSpan>): AnnotatedString {
    val builder = AnnotatedString.Builder(text)
    spans.forEach { span ->
        val start = span.start.coerceIn(0, text.length)
        val end = span.end.coerceIn(start, text.length)
        if (end > start) builder.addStyle(span.toSpanStyle(), start, end)
    }
    return builder.toAnnotatedString()
}

/**
 * Affiche les couleurs et tailles dans le champ de saisie.
 * La longueur du texte est inchangée, donc les positions du curseur restent valides.
 */
class SpanVisualTransformation(private val spans: List<StyleSpan>) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText =
        TransformedText(applySpans(text.text, spans), OffsetMapping.Identity)
}
