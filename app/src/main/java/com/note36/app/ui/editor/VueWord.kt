package com.note36.app.ui.editor

import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.material.icons.automirrored.filled.FormatAlignRight
import androidx.compose.material.icons.automirrored.filled.FormatAlignLeft
import androidx.compose.material.icons.filled.FormatAlignJustify
import androidx.compose.material.icons.filled.FormatAlignCenter
import androidx.compose.material.icons.filled.FormatColorFill
import androidx.compose.material.icons.filled.Superscript
import androidx.compose.material.icons.filled.Subscript
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenu
import com.note36.app.data.TAILLES_POINTS
import com.note36.app.data.Alignement
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.FormatListBulleted
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.FontDownload
import androidx.compose.material.icons.filled.FormatBold
import androidx.compose.material.icons.filled.FormatClear
import androidx.compose.material.icons.filled.FormatColorText
import androidx.compose.material.icons.filled.FormatItalic
import androidx.compose.material.icons.filled.FormatListNumbered
import androidx.compose.material.icons.filled.FormatStrikethrough
import androidx.compose.material.icons.filled.FormatUnderlined
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.LightMode
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SortByAlpha
import androidx.compose.material.icons.filled.TableChart
import androidx.compose.material.icons.filled.TextDecrease
import androidx.compose.material.icons.filled.TextIncrease
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.note36.app.data.Attribut
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.PageWord
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import com.note36.app.data.TextStyles
import com.note36.app.ui.common.SpanVisualTransformation
import com.note36.app.ui.common.annotateLinks
import com.note36.app.ui.common.openLink
import com.note36.app.ui.theme.Palette
import kotlin.math.roundToInt

/*
 * Vue « Word » du téléphone (1.16).
 *
 * Même principe que dans le navigateur : les blocs de la note, présentés comme une page — pas de
 * cadres, un ruban d'outils en haut, la ligne du curseur surlignée. Pas de numéros de ligne sur le
 * téléphone (1.16, à la demande : ils prenaient de la largeur sans servir sur un petit écran). Un paragraphe reste un champ de saisie (Android n'a pas d'éditeur unique
 * mêlant texte, tableaux et images) ; les champs s'enchaînent sans bordure, et se lisent comme une
 * seule page.
 */

/** Marge de gauche de la page (plus de numéros de ligne depuis la 1.16). */
private val GOUTTIERE = 4.dp

/** Place des puces et numéros de liste, dans la marge du texte. */
private val MARQUEUR = 22.dp

/** Couleurs de la page : celles du thème, ou forcées par le « mode nuit » de la page. */
internal class CouleursPage(
    val feuille: Color,
    val gouttiere: Color,
    val numero: Color,
    val texte: Color,
    val courante: Color,
    val accent: Color,
    /** Texte d'un chapeau (1.27) : secondaire, mais lisible (≥ 4,5:1 sur la feuille). */
    val secondaire: Color = texte,
    /** Fond du code en ligne et des blocs de code (1.27) : voir [fondCode]. */
    val fondCode: Color = feuille
)

@Composable
internal fun couleursPage(accent: Color): CouleursPage {
    val c = MaterialTheme.colorScheme
    return CouleursPage(
        feuille = c.surface,
        gouttiere = c.surfaceVariant.copy(alpha = 0.55f),
        numero = c.onSurfaceVariant.copy(alpha = 0.7f),
        texte = c.onSurface,
        courante = c.primary.copy(alpha = 0.08f),
        accent = accent,
        secondaire = couleurSecondaire(c.onSurfaceVariant, c.surface, c.onSurface),
        fondCode = fondCode(c.surface, c.onSurface)
    )
}

// ---------------------------------------------------------------------------- ruban

@Composable
private fun Outil(icone: ImageVector, nom: String, actif: Boolean = false, onClick: () -> Unit) {
    IconButton(
        onClick = onClick,
        modifier = Modifier
            .size(40.dp)
            .background(if (actif) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent, CircleShape)
    ) {
        Icon(icone, contentDescription = if (actif) "$nom (actif)" else nom, modifier = Modifier.size(22.dp))
    }
}

@Composable
private fun Separateur() {
    VerticalDivider(modifier = Modifier.height(28.dp).padding(horizontal = 4.dp))
}

/**
 * Ruban d'outils, façon Word sur mobile : une seule rangée qui défile, par groupes. Il reste en
 * haut de l'écran, au-dessus du clavier, pendant toute la saisie.
 */
@Composable
internal fun RubanTelephone(
    style: StyleSpan?,
    nuit: Boolean,
    mono: Boolean,
    onAttribut: (Attribut) -> Unit,
    onCouleur: (Int) -> Unit,
    onTaille: (Int) -> Unit,
    onTaillePt: (Int) -> Unit,
    onSurligneur: (Int?) -> Unit,
    alignement: Alignement?,
    onAligner: (Alignement?) -> Unit,
    /** Type du paragraphe du curseur : le bouton de liste correspondant s'affiche actif. */
    typeBloc: BlockType? = null,
    onEffacer: () -> Unit,
    onListe: (BlockType) -> Unit,
    onTrier: () -> Unit,
    onTableau: () -> Unit,
    onImage: () -> Unit,
    onRechercher: () -> Unit,
    onNuit: () -> Unit,
    onMono: () -> Unit,
    /** Menu « Styles » (1.27) : ce qu'il montre coché, et l'entrée choisie. */
    etatStyles: com.note36.app.data.MenuStyles.EtatStyles = com.note36.app.data.MenuStyles.EtatStyles(),
    onStyle: (com.note36.app.data.MenuStyles.Style) -> Unit = {}
) {
    // Palette ouverte : « couleur » du texte, « surligneur », ou fermée.
    var palette by remember { mutableStateOf<String?>(null) }
    var tailles by remember { mutableStateOf(false) }
    Surface(tonalElevation = 2.dp) {
        Column(Modifier.fillMaxWidth()) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 6.dp, vertical = 2.dp)
            ) {
                Outil(Icons.Default.FormatBold, "Gras", style?.bold == true) { onAttribut(Attribut.GRAS) }
                Outil(Icons.Default.FormatItalic, "Italique", style?.italic == true) { onAttribut(Attribut.ITALIQUE) }
                Outil(Icons.Default.FormatUnderlined, "Souligné", style?.underline == true) { onAttribut(Attribut.SOULIGNE) }
                Outil(Icons.Default.FormatStrikethrough, "Barré", style?.strike == true) { onAttribut(Attribut.BARRE) }
                Outil(Icons.Default.Subscript, "Indice", style?.position == -1) { onAttribut(Attribut.INDICE) }
                Outil(Icons.Default.Superscript, "Exposant", style?.position == 1) { onAttribut(Attribut.EXPOSANT) }
                Outil(Icons.Default.FormatColorText, "Couleur du texte", palette == "couleur") {
                    palette = if (palette == "couleur") null else "couleur"
                }
                Outil(Icons.Default.FormatColorFill, "Surligneur", palette == "surligneur") {
                    palette = if (palette == "surligneur") null else "surligneur"
                }
                Separateur()
                BoutonStyles(etatStyles, onStyle)
                Separateur()
                Box {
                    TextButton(onClick = { tailles = true }) {
                        Text(style?.taillePt?.let { "$it pt" } ?: "Taille", style = MaterialTheme.typography.labelLarge)
                    }
                    DropdownMenu(expanded = tailles, onDismissRequest = { tailles = false }) {
                        TAILLES_POINTS.forEach { pt ->
                            DropdownMenuItem(
                                text = { Text("$pt pt") },
                                onClick = {
                                    tailles = false
                                    onTaillePt(pt)
                                }
                            )
                        }
                    }
                }
                Outil(Icons.Default.TextIncrease, "Agrandir le texte") { onTaille(1) }
                Outil(Icons.Default.TextDecrease, "Réduire le texte") { onTaille(-1) }
                Outil(Icons.Default.FormatClear, "Effacer la mise en forme") { onEffacer() }
                Separateur()
                Outil(Icons.AutoMirrored.Filled.FormatListBulleted, "Liste à puces", typeBloc == BlockType.BULLET) { onListe(BlockType.BULLET) }
                Outil(Icons.Default.FormatListNumbered, "Liste numérotée", typeBloc == BlockType.NUMBERED) { onListe(BlockType.NUMBERED) }
                Outil(Icons.Default.SortByAlpha, "Trier les lignes") { onTrier() }
                Separateur()
                Outil(Icons.AutoMirrored.Filled.FormatAlignLeft, "Aligner à gauche", alignement == null) { onAligner(null) }
                Outil(Icons.Default.FormatAlignCenter, "Centrer", alignement == Alignement.CENTRE) { onAligner(Alignement.CENTRE) }
                Outil(Icons.AutoMirrored.Filled.FormatAlignRight, "Aligner à droite", alignement == Alignement.DROITE) { onAligner(Alignement.DROITE) }
                Outil(Icons.Default.FormatAlignJustify, "Justifier", alignement == Alignement.JUSTIFIE) { onAligner(Alignement.JUSTIFIE) }
                Separateur()
                Outil(Icons.Default.TableChart, "Insérer un tableau") { onTableau() }
                Outil(Icons.Default.Image, "Insérer une image") { onImage() }
                Separateur()
                Outil(Icons.Default.Search, "Rechercher et remplacer") { onRechercher() }
                Outil(if (nuit) Icons.Default.LightMode else Icons.Default.DarkMode, if (nuit) "Page claire" else "Page sombre (mode nuit)") { onNuit() }
                Outil(Icons.Default.FontDownload, "Police à chasse fixe", mono) { onMono() }
            }
            val mode = palette
            if (mode != null) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 12.dp, vertical = 8.dp)
                ) {
                    if (mode == "surligneur") {
                        TextButton(onClick = {
                            palette = null
                            onSurligneur(null)
                        }) { Text("Aucun") }
                    }
                    Palette.accents.forEachIndexed { index, couleur ->
                        val choisie = (if (mode == "surligneur") style?.highlight else style?.colorIndex) == index
                        Box(
                            modifier = Modifier
                                .size(28.dp)
                                .background(couleur, CircleShape)
                                .border(
                                    if (choisie) 3.dp else 1.dp,
                                    MaterialTheme.colorScheme.onSurfaceVariant,
                                    CircleShape
                                )
                                .selectable(choisie, role = Role.RadioButton) {
                                    palette = null
                                    if (mode == "surligneur") onSurligneur(index) else onCouleur(index)
                                }
                                .semantics { contentDescription = Palette.noms[index] }
                        )
                    }
                }
            }
            HorizontalDivider()
        }
    }
}

// ---------------------------------------------------------------------------- page


/**
 * Un bloc dans la page : un paragraphe ou une liste comme un champ sans bordure, avec sa marge de
 * numéros ; un tableau ou une image avec ses outils de la vue blocs.
 */
@Composable
internal fun BlocPage(
    block: Block,
    /** Premier numéro d'une liste numérotée : la numérotation continue d'une liste à l'autre. */
    numeroListe: Int,
    editing: Boolean,
    mono: Boolean,
    couleurs: CouleursPage,
    onChange: (Block) -> Unit,
    onDelete: () -> Unit,
    onMove: (Int) -> Unit,
    onRequestEdit: () -> Unit,
    onSelectionChange: (blockId: String, cellKey: String?, selection: TextRange) -> Unit,
    /** Position où placer le curseur dans ce paragraphe (après une fusion, une conversion…). */
    focusOffset: Int? = null,
    onFocusServi: () -> Unit = {},
    /** Effacement au tout début du paragraphe : il rejoint celui du dessus. */
    onEffacerDebut: () -> Unit = {},
    onCollerTableau: (position: Int, grille: List<List<String>>) -> Unit = { _, _ -> },
    /**
     * Entrée tapée en [position] d'un chapeau ou d'un bloc de code (1.27) : rend vrai si l'appelant
     * l'a traitée lui-même (sortie du bloc de code, chapeau coupé), faux pour un simple saut de ligne.
     */
    onEntree: (position: Int) -> Boolean = { false }
) {
    val gouttierePx = with(LocalDensity.current) { GOUTTIERE.toPx() }
    val fond = Modifier
        .fillMaxWidth()
        .background(couleurs.feuille)

    if (block.type == BlockType.TABLE || block.type == BlockType.IMAGE) {
        Box(fond) {
            Column(Modifier.padding(start = GOUTTIERE + 6.dp, end = 4.dp, top = 4.dp, bottom = 6.dp)) {
                if (editing) {
                    Row(horizontalArrangement = Arrangement.End, modifier = Modifier.fillMaxWidth()) {
                        IconButton(onClick = { onMove(-1) }, modifier = Modifier.size(28.dp)) {
                            Icon(Icons.Default.ArrowUpward, contentDescription = "Monter", modifier = Modifier.size(16.dp))
                        }
                        IconButton(onClick = { onMove(1) }, modifier = Modifier.size(28.dp)) {
                            Icon(Icons.Default.ArrowDownward, contentDescription = "Descendre", modifier = Modifier.size(16.dp))
                        }
                        IconButton(onClick = onDelete, modifier = Modifier.size(28.dp)) {
                            Icon(
                                Icons.Default.Close,
                                contentDescription = if (block.type == BlockType.TABLE) "Supprimer le tableau" else "Supprimer l'image",
                                modifier = Modifier.size(16.dp)
                            )
                        }
                    }
                }
                if (block.type == BlockType.TABLE) {
                    TableBlockEditor(
                        table = block.table ?: TableData(),
                        editing = editing,
                        accent = couleurs.accent,
                        onChange = { onChange(block.copy(table = it)) },
                        onTextClick = onRequestEdit,
                        onCellSelection = { cle, sel -> onSelectionChange(block.id, cle, sel) }
                    )
                } else {
                    ImageBlockView(block = block, editing = editing, onChange = onChange, onRequestEdit = {
                        onRequestEdit()
                        // Toucher l'image la rend « active » : les boutons d'alignement du ruban agissent dessus.
                        onSelectionChange(block.id, null, TextRange.Zero)
                    })
                }
            }
        }
        return
    }

    /*
     * ⚠️ Un caractère invisible précède le texte du champ (SENTINELLE), masqué à l'affichage.
     *
     * Le clavier d'Android n'envoie rien quand on efface au tout début d'un champ : il n'y a rien
     * à effacer. On ne pouvait donc pas savoir qu'il fallait remonter sur la ligne du dessus
     * (1.16). Avec la sentinelle, cet effacement la supprime — c'est le signal ; elle est aussitôt
     * remise, et le paragraphe rejoint celui du dessus. Le curseur ne peut jamais se placer avant
     * elle (voir [SansSentinelle]).
     */
    var mise by remember { mutableStateOf<TextLayoutResult?>(null) }
    var champ by remember(block.id) { mutableStateOf(TextFieldValue(SENTINELLE + block.text, TextRange(1 + block.text.length))) }
    var focus by remember { mutableStateOf(false) }
    val demandeFocus = remember { FocusRequester() }
    if (champ.text.drop(1) != block.text) {
        // Le texte a changé sans passer par le clavier (annuler, remplacer, trier…).
        val position = (champ.selection.start - 1).coerceIn(0, block.text.length)
        champ = TextFieldValue(SENTINELLE + block.text, TextRange(position + 1))
    }
    LaunchedEffect(focusOffset) {
        val cible = focusOffset ?: return@LaunchedEffect
        kotlinx.coroutines.delay(40)
        champ = champ.copy(selection = TextRange(cible.coerceIn(0, block.text.length) + 1))
        runCatching { demandeFocus.requestFocus() }
        onSelectionChange(block.id, null, TextRange(cible.coerceIn(0, block.text.length)))
        onFocusServi()
    }

    val liste = block.type == BlockType.BULLET || block.type == BlockType.NUMBERED
    // Menu « Styles » (1.27) : bloc de code et chapeau.
    val code = block.estCode
    val chapeau = block.estChapeau
    val retrait = GOUTTIERE + 8.dp + (if (liste) MARQUEUR else 0.dp) + (if (code) MARGE_CODE else 0.dp)
    val lignes = remember(block.text) { block.text.split("\n") }
    val debuts = remember(block.text) {
        var d = 0
        lignes.map { l -> d.also { d += l.length + 1 } }
    }
    val styleTexte = MaterialTheme.typography.bodyLarge.let {
        when {
            // Bloc de code : chasse fixe, un peu plus petite (elle paraît plus grande).
            code -> it.copy(fontFamily = FontFamily.Monospace, fontSize = 14.sp, lineHeight = 21.sp)
            mono -> it.copy(fontFamily = FontFamily.Monospace, fontSize = 15.sp)
            else -> it
        }
    }.let {
        // Chapeau : 2 pt de plus (1 pt = 4/3 sp), couleur secondaire.
        if (chapeau) it.copy(fontSize = (it.fontSize.value + DEUX_POINTS).sp, lineHeight = (it.lineHeight.value + DEUX_POINTS).sp) else it
    }.copy(color = if (chapeau) couleurs.secondaire else couleurs.texte, textAlign = alignementTexte(block))
    val densite = LocalDensity.current
    val retraitPx = with(densite) { retrait.toPx() }
    val marqueurPx = with(densite) { MARQUEUR.toPx() }

    val haut = with(densite) { 2.dp.toPx() }
    val arrondi = with(densite) { 4.dp.toPx() }
    Box(
        fond.drawBehind {
            // Bloc de code : une bande arrondie sur toute la largeur de la page.
            if (code) {
                drawRoundRect(
                    couleurs.fondCode,
                    topLeft = Offset(gouttierePx + 2.dp.toPx(), 1.dp.toPx()),
                    size = Size(size.width - gouttierePx - 6.dp.toPx(), size.height - 2.dp.toPx()),
                    cornerRadius = androidx.compose.ui.geometry.CornerRadius(arrondi, arrondi)
                )
            }
            // Code en ligne : un fond gris arrondi sous chaque morceau (inutile dans un bloc de code).
            val mc = mise
            if (!code && mc != null) {
                block.spans.filter { it.code }.forEach { portion ->
                    rectanglesDuCode(mc, portion.start, portion.end).forEach { r ->
                        drawRoundRect(
                            couleurs.fondCode,
                            topLeft = Offset(retraitPx + r.left - 2.dp.toPx(), haut + r.top + 1.dp.toPx()),
                            size = Size(r.width + 4.dp.toPx(), r.height - 2.dp.toPx()),
                            cornerRadius = androidx.compose.ui.geometry.CornerRadius(arrondi, arrondi)
                        )
                    }
                }
            }
            // La ligne du curseur, surlignée comme dans Notepad.
            val m = mise
            if (focus && editing && m != null) {
                val ligne = m.getLineForOffset((champ.selection.start - 1).coerceIn(0, m.layoutInput.text.length))
                drawRect(
                    couleurs.courante,
                    topLeft = Offset(gouttierePx, m.getLineTop(ligne) + 2.dp.toPx()),
                    size = Size(size.width - gouttierePx, m.getLineBottom(ligne) - m.getLineTop(ligne))
                )
            }
        }
    ) {
        /*
         * Puces et numéros de liste : placés juste à gauche du premier caractère de chaque
         * élément, pour suivre le texte quand il est centré ou aligné à droite (1.17). Chaque
         * ligne a son numéro, même vide, comme dans Word.
         */
        val m = mise
        if (m != null && liste) {
            /*
             * ⚠️ La mise en page date de l'affichage précédent : juste après une frappe, elle décrit
             * encore l'ancien texte, plus court (plantage de la 1.17). On borne donc chaque position
             * à SA longueur ; la puce se recale à l'image suivante.
             */
            val longueur = m.layoutInput.text.length
            lignes.forEachIndexed { k, _ ->
                val debut = debuts[k].coerceAtMost(longueur)
                val top = m.getLineTop(m.getLineForOffset(debut))
                val x = m.getHorizontalPosition(debut, true)
                val decalage = IntOffset(
                    (retraitPx + x - marqueurPx).roundToInt().coerceAtLeast(0),
                    (top + with(densite) { 2.dp.toPx() }).roundToInt()
                )
                Text(
                    if (block.type == BlockType.BULLET) "•" else "${numeroListe + k}.",
                    style = styleTexte.copy(color = couleurs.accent, textAlign = androidx.compose.ui.text.style.TextAlign.Start),
                    maxLines = 1,
                    modifier = Modifier.offset { decalage }.width(MARQUEUR)
                )
            }
        }

        DefilementCode(code) { largeur ->
        if (editing) {
            BasicTextField(
                value = champ,
                onValueChange = { nouveau ->
                    if (!nouveau.text.startsWith(SENTINELLE)) {
                        if (nouveau.text == champ.text.drop(1)) {
                            // Seule la sentinelle est partie : effacement au tout début du paragraphe.
                            champ = champ.copy(selection = TextRange(1))
                            onEffacerDebut()
                            return@BasicTextField
                        }
                        // « Tout sélectionner » puis effacer ou taper : on remet la sentinelle devant.
                        val texte = nouveau.text
                        val portions = TextStyles.remap(block.spans, block.text, texte)
                        champ = TextFieldValue(SENTINELLE + texte, TextRange(nouveau.selection.end + 1))
                        onSelectionChange(block.id, null, TextRange(nouveau.selection.end))
                        onChange(block.copy(text = texte, spans = portions))
                        return@BasicTextField
                    }
                    val texte = nouveau.text.substring(1)
                    // Entrée dans un bloc de code ou un chapeau (1.27) : l'appelant décide s'il
                    // s'agit d'un simple saut de ligne ou d'une sortie du bloc.
                    if ((code || chapeau) && texte.length == block.text.length + 1 && nouveau.selection.collapsed) {
                        val p = nouveau.selection.start - 2
                        if (p in texte.indices && texte[p] == '\n' && texte.removeRange(p, p + 1) == block.text && onEntree(p)) {
                            return@BasicTextField
                        }
                    }
                    // Tab dans un bloc de code (1.27) : quatre espaces, comme sur le PC, et non
                    // une tabulation dont la largeur changerait d'un éditeur à l'autre.
                    if (code && nouveau.selection.collapsed) {
                        val espaces = com.note36.app.data.MenuStyles.tabulationEnEspaces(block.text, texte, nouveau.selection.start - 1)
                        if (espaces != null) {
                            val (avecEspaces, curseur) = espaces
                            champ = TextFieldValue(SENTINELLE + avecEspaces, TextRange(curseur + 1))
                            onSelectionChange(block.id, null, TextRange(curseur))
                            onChange(block.copy(text = avecEspaces, spans = TextStyles.remap(block.spans, block.text, avecEspaces)))
                            return@BasicTextField
                        }
                    }
                    // Un tableau collé (cellules séparées par des tabulations) devient un vrai
                    // tableau sous la ligne du curseur, au lieu d'un texte plein de tabulations.
                    // Pas dans un bloc de code : on y colle du texte brut, tabulations comprises.
                    if (!code && texte.length > block.text.length) {
                        val prefixe = block.text.commonPrefixWith(texte).length
                        val suffixe = block.text.substring(prefixe).commonSuffixWith(texte.substring(prefixe)).length
                        val insere = texte.substring(prefixe, texte.length - suffixe)
                        // Une tabulation seule est la touche Tab (clavier physique), pas un tableau
                        // vide d'une ligne et deux colonnes : elle reste dans le texte.
                        val grille = if ('	' in insere && insere != "\t") com.note36.app.data.CopieTableau.depuisTexte(insere) else null
                        if (grille != null) {
                            onCollerTableau(prefixe, grille)
                            return@BasicTextField
                        }
                    }
                    val selection = TextRange(
                        (nouveau.selection.start - 1).coerceAtLeast(0),
                        (nouveau.selection.end - 1).coerceAtLeast(0)
                    )
                    val portions = TextStyles.remap(block.spans, block.text, texte)
                    champ = if (nouveau.selection.min == 0) nouveau.copy(selection = TextRange(1, maxOf(1, nouveau.selection.max))) else nouveau
                    onSelectionChange(block.id, null, selection)
                    if (texte != block.text || portions != block.spans) {
                        onChange(block.copy(text = texte, spans = portions))
                    }
                },
                textStyle = styleTexte,
                visualTransformation = SansSentinelle(block.spans),
                cursorBrush = SolidColor(couleurs.accent),
                onTextLayout = { mise = it },
                modifier = largeur
                    .padding(start = retrait, end = 8.dp, top = 2.dp, bottom = 2.dp)
                    .focusRequester(demandeFocus)
                    .onFocusChanged { etat ->
                        focus = etat.isFocused
                        if (etat.isFocused) {
                            val s = champ.selection
                            onSelectionChange(block.id, null, TextRange((s.start - 1).coerceAtLeast(0), (s.end - 1).coerceAtLeast(0)))
                        }
                    }
            )
        } else {
            val contexte = LocalContext.current
            val texte = remember(block.text, block.spans, couleurs.accent) {
                // Fond du code en ligne dessiné arrondi derrière le texte (voir plus haut).
                annotateLinks(block.text, couleurs.accent, block.spans, fondCode = Color.Unspecified) { openLink(contexte, it) }
            }
            Text(
                texte,
                style = styleTexte,
                // Bloc de code : pas de retour à la ligne automatique, le bloc défile de côté.
                softWrap = !code,
                onTextLayout = { mise = it },
                modifier = largeur
                    .clickable(onClick = onRequestEdit)
                    .padding(start = retrait, end = 8.dp, top = 2.dp, bottom = 2.dp)
            )
        }
        }
    }
}

/** Marge intérieure de la bande d'un bloc de code, à gauche du texte. */
private val MARGE_CODE = 6.dp

/** 2 points en sp (1 pt = 4/3 sp) : ce qu'un chapeau a de plus que le texte courant. */
private const val DEUX_POINTS = 8f / 3f

/**
 * Un bloc de code ne va pas à la ligne : son texte est posé dans une bande qui défile de côté,
 * au moins aussi large que la page (pour que toute la bande réponde au toucher). Le défilement
 * suit aussi le curseur (Compose amène le curseur en vue dans le conteneur qui défile).
 * Ailleurs, le texte prend simplement toute la largeur.
 */
@Composable
private fun DefilementCode(actif: Boolean, contenu: @Composable (Modifier) -> Unit) {
    if (!actif) {
        contenu(Modifier.fillMaxWidth())
        return
    }
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxWidth()) {
        val largeurPage = maxWidth
        Box(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
            contenu(Modifier.widthIn(min = largeurPage))
        }
    }
}

/** Caractère invisible en tête de chaque champ de la page : voir [BlocPage]. */
private const val SENTINELLE = "\u200B"

/**
 * Affiche le texte sans sa sentinelle, avec ses mises en forme, et interdit au curseur de se
 * placer avant elle : la position affichée 0 correspond à la position 1 du champ.
 */
private class SansSentinelle(private val portions: List<StyleSpan>) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val visible = text.text.removePrefix(SENTINELLE)
        val decalage = text.text.length - visible.length
        return TransformedText(
            com.note36.app.ui.common.applySpans(visible, portions, fondCode = Color.Unspecified),
            object : OffsetMapping {
                override fun originalToTransformed(offset: Int): Int = (offset - decalage).coerceIn(0, visible.length)
                override fun transformedToOriginal(offset: Int): Int = (offset + decalage).coerceIn(decalage, text.text.length)
            }
        )
    }
}


/** Une ligne où écrire après un tableau ou une image qui termine la note. */
@Composable
internal fun LigneAEcrire(couleurs: CouleursPage, onClick: () -> Unit) {
    val gouttierePx = with(LocalDensity.current) { GOUTTIERE.toPx() }
    Box(
        Modifier
            .fillMaxWidth()
            .background(couleurs.feuille)
            .drawBehind { drawRect(couleurs.gouttiere, size = Size(gouttierePx, size.height)) }
            .clickable(onClick = onClick)
            .padding(start = GOUTTIERE + 8.dp, top = 10.dp, bottom = 10.dp)
    ) {
        Text("Appuyez pour écrire ici…", style = MaterialTheme.typography.bodyMedium, color = couleurs.numero)
    }
}

/** Barre d'état façon Notepad, sous la page. */
@Composable
internal fun BarreEtatWord(texte: String) {
    Surface(tonalElevation = 2.dp) {
        Text(
            texte,
            style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 12.dp, vertical = 6.dp)
        )
    }
}

/** Rechercher et remplacer dans toute la note. */
@Composable
internal fun RechercheWord(blocs: List<Block>, onRemplacer: (List<Block>, Int) -> Unit, onFermer: () -> Unit) {
    var cherche by remember { mutableStateOf("") }
    var par by remember { mutableStateOf("") }
    val total = remember(cherche, blocs) { PageWord.compter(blocs, cherche) }
    AlertDialog(
        onDismissRequest = onFermer,
        title = { Text("Rechercher et remplacer") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = cherche, onValueChange = { cherche = it }, label = { Text("Rechercher") }, singleLine = true)
                Text(
                    if (cherche.isEmpty()) " " else if (total == 0) "Aucun résultat" else "$total résultat(s)",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
                OutlinedTextField(value = par, onValueChange = { par = it }, label = { Text("Remplacer par") }, singleLine = true)
            }
        },
        confirmButton = {
            TextButton(enabled = total > 0, onClick = {
                val (nouveaux, n) = PageWord.remplacerTout(blocs, cherche, par)
                onRemplacer(nouveaux, n)
            }) { Text("Tout remplacer") }
        },
        dismissButton = { TextButton(onClick = onFermer) { Text("Fermer") } }
    )
}

/** Alignement d'un paragraphe, pour Compose. */
internal fun alignementTexte(bloc: Block): androidx.compose.ui.text.style.TextAlign = when (Alignement.depuis(bloc.alignement)) {
    Alignement.CENTRE -> androidx.compose.ui.text.style.TextAlign.Center
    Alignement.DROITE -> androidx.compose.ui.text.style.TextAlign.End
    Alignement.JUSTIFIE -> androidx.compose.ui.text.style.TextAlign.Justify
    null -> androidx.compose.ui.text.style.TextAlign.Start
}
