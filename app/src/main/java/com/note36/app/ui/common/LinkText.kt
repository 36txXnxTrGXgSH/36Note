package com.note36.app.ui.common

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import com.note36.app.data.StyleSpan
import com.note36.app.util.AppForeground

/** Adresse web : `http(s)://…` ou `www.…`. */
private const val MOTIF_URL =
    "((https?://|www\\.)[\\w\\-@:%._+~#=]{1,256}\\.[a-z]{2,10}\\b[\\w\\-@:%_+.~#?&/=()]*)"

/**
 * Détection des liens dans le texte : http(s), www., adresses e-mail et numéros de téléphone.
 *
 * ⚠️ Le motif du téléphone est **strict** depuis la 1.13 : des chiffres séparés au plus par UN
 * espace, point ou tiret, au moins neuf chiffres, et jamais collé à une barre oblique. L'ancien
 * motif (« n'importe quels chiffres, espaces, tirets et parenthèses ») prenait des périodes
 * comme « 2018 - 01/2024 » pour des numéros. Le même motif vit dans `app.js` (page du PC).
 */
private val linkRegex = Regex(
    MOTIF_URL +
        "|([\\w.+-]+@[\\w-]+\\.[a-z]{2,10})" +
        "|((?<![\\w/])\\+?\\d(?:[ .-]?\\d){8,14}(?![\\w/]))",
    RegexOption.IGNORE_CASE
)

private val urlRegex = Regex(MOTIF_URL, RegexOption.IGNORE_CASE)

fun findLinks(text: String): List<String> = linkRegex.findAll(text).map { it.value }.toList()

/** Seulement les adresses web : ce que liste la section « Liens détectés ». */
fun findUrls(text: String): List<String> = urlRegex.findAll(text).map { it.value }.toList()

fun normalizeLink(raw: String): String = when {
    raw.startsWith("http://", true) || raw.startsWith("https://", true) -> raw
    raw.contains("@") && !raw.contains(" ") -> "mailto:$raw"
    raw.startsWith("www.", true) -> "https://$raw"
    raw.firstOrNull()?.isDigit() == true || raw.startsWith("+") -> "tel:" + raw.filter { it.isDigit() || it == '+' }
    else -> "https://$raw"
}

/** Ouvre un lien détecté avec l'application appropriée (navigateur, mail, téléphone). */
fun openLink(context: Context, raw: String) {
    val uri = runCatching { Uri.parse(normalizeLink(raw)) }.getOrNull() ?: return
    val intent = Intent(Intent.ACTION_VIEW, uri).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
    try {
        context.startActivity(intent)
        // Après le lancement seulement : si aucune application ne sait ouvrir ce lien,
        // le drapeau resterait armé et ferait sauter le reverrouillage suivant.
        AppForeground.expectExternalActivity()
    } catch (e: ActivityNotFoundException) {
        Toast.makeText(context, "Aucune application pour ouvrir ce lien", Toast.LENGTH_SHORT).show()
    }
}

/**
 * Construit le texte affiché : mises en forme de l'utilisateur (couleur, taille)
 * puis les liens détectés, rendus cliquables par-dessus.
 */
fun annotateLinks(
    text: String,
    linkColor: Color,
    spans: List<StyleSpan> = emptyList(),
    /** Fond du code en ligne ; [Color.Unspecified] quand l'appelant le dessine lui-même. */
    fondCode: Color = FOND_CODE_SIMPLE,
    onLink: (String) -> Unit = {}
): AnnotatedString = buildAnnotatedString {
    // Majuscules à l'affichage seulement (D-061) : même longueur, les liens restent en place.
    append(com.note36.app.data.MenuStyles.texteAffiche(text, spans))

    spans.forEach { span ->
        val start = span.start.coerceIn(0, text.length)
        val end = span.end.coerceIn(start, text.length)
        if (end > start) addStyle(span.toSpanStyle(fondCode), start, end)
    }

    val linkStyles = TextLinkStyles(
        style = SpanStyle(color = linkColor, textDecoration = TextDecoration.Underline)
    )
    linkRegex.findAll(text).forEach { match ->
        val raw = match.value
        addLink(
            // L'ouverture passe par notre propre logique : « www. », les e-mails et les
            // numéros de téléphone ne sont pas des URL utilisables telles quelles.
            clickable = LinkAnnotation.Clickable(
                tag = raw,
                styles = linkStyles,
                linkInteractionListener = { onLink(raw) }
            ),
            start = match.range.first,
            end = match.range.last + 1
        )
    }
}

/**
 * Texte affiché en lecture : les liens y sont cliquables.
 * Un appui ailleurs que sur un lien déclenche [onTextClick] (passage en édition) ; le lien,
 * plus profond dans l'arbre, reçoit et consomme l'appui avant le conteneur.
 */
@Composable
fun LinkifiedText(
    text: String,
    modifier: Modifier = Modifier,
    style: TextStyle = MaterialTheme.typography.bodyLarge,
    color: Color = MaterialTheme.colorScheme.onSurface,
    linkColor: Color = MaterialTheme.colorScheme.primary,
    spans: List<StyleSpan> = emptyList(),
    onTextClick: (() -> Unit)? = null
) {
    val context = LocalContext.current
    val annotated = remember(text, linkColor, spans) {
        annotateLinks(text, linkColor, spans) { raw -> openLink(context, raw) }
    }
    Box(modifier = if (onTextClick == null) modifier else modifier.clickable(onClick = onTextClick)) {
        Text(text = annotated, style = style.copy(color = color))
    }
}
