package com.note36.app.ui.editor

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import com.note36.app.data.MenuStyles
import com.note36.app.ui.theme.Palette

/*
 * Menu « Styles » du ruban et rendu de ses styles dans la page (1.27, D-061).
 *
 * - **Fond du code** : aucune couleur de thème en plus ; la feuille teintée vers la couleur du
 *   texte ([fondCode]), assez peu pour que le texte y garde un contraste d'au moins 4,5:1 — la
 *   même règle que le PC (`styles_texte::fond_code`), vérifiée en clair, en sombre et dans le mode
 *   nuit forcé de la page.
 * - **Chapeau** : +2 pt, couleur secondaire (elle aussi à 4,5:1 au moins sur la feuille).
 * - **Bloc de code** : bande arrondie sur toute la largeur, chasse fixe, sans retour à la ligne
 *   automatique ; le bloc défile de côté.
 */

/** Contraste minimal du texte sur son fond (WCAG AA). */
internal const val CONTRASTE_MIN = 4.5f

/** Part de la couleur du texte mêlée à la feuille pour le fond du code, au plus. */
private const val TEINTE_CODE = 0.12f

/** Rapport de contraste WCAG entre deux couleurs opaques. */
internal fun contraste(a: Color, b: Color): Float {
    val la = a.luminance()
    val lb = b.luminance()
    return (maxOf(la, lb) + 0.05f) / (minOf(la, lb) + 0.05f)
}

/** Mélange linéaire de deux couleurs (composantes sRGB, comme `lerp_to_gamma` du PC). */
private fun melange(a: Color, b: Color, t: Float): Color = Color(
    red = a.red + (b.red - a.red) * t,
    green = a.green + (b.green - a.green) * t,
    blue = a.blue + (b.blue - a.blue) * t,
    alpha = 1f
)

/**
 * Fond du code (en ligne et bloc) : la [feuille] teintée vers le [texte], de moins en moins tant
 * que le texte n'y atteint pas [CONTRASTE_MIN].
 */
internal fun fondCode(feuille: Color, texte: Color): Color {
    val opaque = feuille.copy(alpha = 1f)
    var t = TEINTE_CODE
    while (true) {
        val c = melange(opaque, texte.copy(alpha = 1f), t)
        if (t <= 0.02f || contraste(texte, c) >= CONTRASTE_MIN) return c
        t -= 0.01f
    }
}

/** Couleur secondaire du chapeau : [voulue] si elle reste lisible sur la [feuille], sinon le [texte]. */
internal fun couleurSecondaire(voulue: Color, feuille: Color, texte: Color): Color =
    if (contraste(voulue.copy(alpha = 1f), feuille.copy(alpha = 1f)) >= CONTRASTE_MIN) voulue else texte

/**
 * Rectangles du code en ligne entre [debut] et [fin] dans une mise en page : un par ligne
 * affichée. ⚠️ La mise en page peut dater de l'image précédente (plus courte, 1.18) : tout est
 * borné à sa propre longueur.
 */
internal fun rectanglesDuCode(mise: TextLayoutResult, debut: Int, fin: Int): List<Rect> {
    val longueur = mise.layoutInput.text.length
    val a0 = debut.coerceIn(0, longueur)
    val b0 = fin.coerceIn(a0, longueur)
    if (b0 <= a0) return emptyList()
    val sortie = mutableListOf<Rect>()
    for (ligne in mise.getLineForOffset(a0)..mise.getLineForOffset(b0 - 1)) {
        val a = maxOf(a0, mise.getLineStart(ligne))
        val b = minOf(b0, mise.getLineEnd(ligne, visibleEnd = true))
        if (b <= a) continue
        val gauche = mise.getBoundingBox(a)
        val droite = mise.getBoundingBox(b - 1)
        sortie += Rect(
            minOf(gauche.left, droite.left), mise.getLineTop(ligne),
            maxOf(gauche.right, droite.right), mise.getLineBottom(ligne)
        )
    }
    return sortie
}

/** Libellé d'une entrée du menu, dessiné dans son propre style. */
@Composable
internal fun apercuStyle(style: MenuStyles.Style): AnnotatedString {
    val c = MaterialTheme.colorScheme
    val fond = fondCode(c.surface, c.onSurface)
    val mono = SpanStyle(fontFamily = FontFamily.Monospace)
    return buildAnnotatedString {
        when (style) {
            MenuStyles.Style.CODE_EN_LIGNE -> withStyle(mono.copy(background = fond)) { append(style.libelle) }
            MenuStyles.Style.MACHINE_A_ECRIRE -> withStyle(mono) { append(style.libelle) }
            MenuStyles.Style.SURLIGNEUR -> withStyle(
                SpanStyle(
                    background = Palette.accent(MenuStyles.TEINTE_SURLIGNEUR).copy(alpha = 0.85f),
                    color = Color(0xFF1B1D21)
                )
            ) { append(style.libelle) }
            MenuStyles.Style.PETIT -> withStyle(SpanStyle(fontSize = 0.82.em)) { append(style.libelle) }
            MenuStyles.Style.MAJUSCULES -> append(
                MenuStyles.texteAffiche(style.libelle, listOf(com.note36.app.data.StyleSpan(0, style.libelle.length, majuscules = true)))
            )
            MenuStyles.Style.CHAPEAU -> withStyle(
                SpanStyle(fontSize = 1.18.em, color = couleurSecondaire(c.onSurfaceVariant, c.surface, c.onSurface))
            ) { append(style.libelle) }
            MenuStyles.Style.BLOC_DE_CODE -> withStyle(mono.copy(background = fond)) { append(" ${style.libelle} ") }
            MenuStyles.Style.EFFACER -> append(style.libelle)
        }
    }
}

/**
 * Bouton « Styles » du ruban et son menu : chaque entrée dessinée dans son style, cochée quand
 * il est actif ; un second appui le retire (c'est l'appelant qui décide, d'après [etat]).
 */
@Composable
internal fun BoutonStyles(etat: MenuStyles.EtatStyles, onStyle: (MenuStyles.Style) -> Unit) {
    var ouvert by remember { mutableStateOf(false) }
    Box {
        TextButton(
            onClick = { ouvert = true },
            modifier = Modifier.semantics { contentDescription = "Styles" }
        ) {
            Text("Styles ▾", style = MaterialTheme.typography.labelLarge)
        }
        DropdownMenu(expanded = ouvert, onDismissRequest = { ouvert = false }) {
            var groupe: MenuStyles.Groupe? = null
            MenuStyles.Style.entries.forEach { style ->
                if (groupe != null && groupe != style.groupe) HorizontalDivider()
                groupe = style.groupe
                val actif = etat.actif(style)
                DropdownMenuItem(
                    text = { Text(apercuStyle(style)) },
                    leadingIcon = {
                        if (actif) Icon(Icons.Default.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                        else Spacer(Modifier.size(24.dp))
                    },
                    enabled = etat.permis(style),
                    onClick = {
                        ouvert = false
                        onStyle(style)
                    },
                    modifier = Modifier.semantics {
                        contentDescription = if (actif) "${style.libelle} (actif)" else style.libelle
                    }
                )
            }
        }
    }
}
