package com.note36.app.ui.editor

import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.material.icons.filled.Add
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import android.content.ClipData
import android.content.ClipboardManager
import android.os.Build
import android.os.PersistableBundle
import android.widget.Toast
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.material3.TextButton
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import com.note36.app.data.CopieTableau
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import com.note36.app.data.TableData
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import com.note36.app.util.AppForeground
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.note36.app.ui.theme.Palette
import com.note36.app.ui.common.LinkifiedText
import com.note36.app.ui.common.SpanVisualTransformation

/** Largeur minimale d'une cellule : en dessous, le texte devient illisible. */
private val MIN_CELL_WIDTH = 96.dp

/** Place réservée aux boutons de suppression de ligne en mode édition. */
private val ROW_ACTION_WIDTH = 32.dp

/** Marge de gauche, en édition, qui porte les « + » posés entre deux lignes. */
private val GUTTER_WIDTH = 24.dp

/** Diamètre d'un « + » d'insertion. */
private val PLUS_SIZE = 20.dp

/** Hauteur du bandeau d'outils des colonnes. */
private val TOOLS_HEIGHT = 32.dp

/** Au-delà de ce nombre de lignes, seules les lignes visibles sont construites. */
private const val VIRTUALIZE_THRESHOLD = 20

/** Hauteur de la fenêtre de défilement d'un grand tableau. */
private val VIRTUAL_VIEWPORT_HEIGHT = 420.dp

private val ROW_HEIGHT = 44.dp

/** La note affichée est-elle protégée par un mot de passe ? Sa copie est alors marquée sensible. */
val LocalNoteProtegee = compositionLocalOf { false }

/** `ClipDescription.EXTRA_IS_SENSITIVE`, dont le nom n'existe qu'à partir d'Android 13. */
private const val COPIE_SENSIBLE = "android.content.extra.IS_SENSITIVE"

/**
 * Tableau éditable : nombre de lignes et de colonnes libre, tri par appui sur l'en-tête,
 * et affichage virtualisé au-delà de quelques dizaines de lignes pour rester fluide
 * même avec plusieurs centaines de lignes importées d'un fichier CSV.
 */
@Composable
fun TableBlockEditor(
    table: TableData,
    editing: Boolean,
    accent: Color,
    onChange: (TableData) -> Unit,
    onTextClick: (() -> Unit)? = null,
    onCellSelection: (cellKey: String?, selection: TextRange) -> Unit = { _, _ -> }
) {
    val protege = LocalNoteProtegee.current
    val scrollState = rememberScrollState()
    val borderColor = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f)
    val headerBackground = accent.copy(alpha = 0.18f)

    var sortedColumn by remember(table.colCount) { mutableIntStateOf(-1) }
    var ascending by remember(table.colCount) { mutableStateOf(true) }

    /*
     * Cellule touchée en lecture, à qui donner le curseur une fois passé en édition.
     *
     * Elle vit ici, et non dans l'écran : le bloc reste le même objet de composition quand
     * l'éditeur bascule en mode saisie, donc cet état survit à la bascule — c'est ce qui
     * permet à la cellule qu'on vient de toucher d'être celle qui reçoit le clavier.
     */
    var celluleAOuvrir by remember { mutableStateOf<String?>(null) }

    val suivreSelection: (String?, TextRange) -> Unit = { cle, selection -> onCellSelection(cle, selection) }

    /*
     * Choix de cellules à copier (1.19) : deux appuis rapides sur une cellule la choisissent,
     * puis le doigt qui glisse — ou un appui sur une autre cellule — étend le rectangle.
     * Le geste est lu AVANT les champs des cellules (passe `Initial`) : sinon le second appui
     * sélectionnerait un mot du champ, et un glissement ferait défiler le tableau.
     */
    var ancre by remember { mutableStateOf<Pair<Int, Int>?>(null) }
    var bout by remember { mutableStateOf<Pair<Int, Int>?>(null) }
    val choix = ancre?.let { a -> CopieTableau.Rectangle.entre(a, bout ?: a) }
        ?.takeIf { it.l1 < table.rowCount && it.c1 < table.colCount }
    val bornes = remember { mutableMapOf<Pair<Int, Int>, Rect>() }
    val dernierAppui = remember { DernierAppui() }
    /** Où est l'image choisie (coordonnées de la racine) : ses coins ne sont pas un « double appui ». */
    val zoneImage = remember { ZoneImageChoisie() }
    var grille by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val contexte = LocalContext.current
    val focusManager = LocalFocusManager.current
    val teinteChoix = accent.copy(alpha = 0.35f)

    /*
     * Images des cellules (1.27, D-064). [imageChoisie] : celle qui montre ses coins et sa croix ;
     * [tailleEnCours] : largeur d'une image dont on tire un coin (la colonne s'élargit avec elle).
     *
     * Les opérations qui attendent un fichier (galerie, presse-papiers, copie, rotation) relisent
     * le tableau **à leur retour** ([tableCourante]) : la saisie a pu continuer entre-temps, et
     * repartir du tableau d'avant l'attente l'effacerait.
     */
    var imageChoisie by remember { mutableStateOf<String?>(null) }
    var tailleEnCours by remember { mutableStateOf<Pair<String, Float>?>(null) }
    var celluleImage by remember { mutableStateOf<Pair<Int, Int>?>(null) }
    val tableCourante by rememberUpdatedState(table)
    val changer by rememberUpdatedState(onChange)
    val portee = rememberCoroutineScope()

    fun poserImage(ligne: Int, colonne: Int, reference: ImageRef?) {
        if (reference == null) {
            Toast.makeText(contexte, "Image illisible : format inconnu ou fichier abîmé.", Toast.LENGTH_SHORT).show()
            return
        }
        val actuelle = tableCourante
        if (ligne !in 0 until actuelle.rowCount || colonne !in 0 until actuelle.colCount) return
        onCellSelection(null, TextRange.Zero)
        ancre = null
        bout = null
        imageChoisie = reference.id
        changer(actuelle.ajouterImage(ligne, colonne, reference))
    }

    val selecteurImage = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        val cible = celluleImage
        celluleImage = null
        if (uri == null || cible == null) return@rememberLauncherForActivityResult
        portee.launch {
            val reference = withContext(Dispatchers.IO) { ImageStore.enregistrer(contexte, uri) }
            poserImage(cible.first, cible.second, reference)
        }
    }

    /** Bouton « Image » du bandeau : une image de la galerie ou des fichiers, dans la cellule. */
    fun choisirImage(ligne: Int, colonne: Int) {
        celluleImage = ligne to colonne
        selecteurImage.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        AppForeground.expectExternalActivity()
    }

    fun pivoterImage(reference: ImageRef, quarts: Int) {
        portee.launch {
            val tournee = withContext(Dispatchers.IO) { ImageStore.pivoter(contexte, reference, quarts) }
            if (tournee == null) {
                Toast.makeText(contexte, "Rotation impossible : image illisible", Toast.LENGTH_SHORT).show()
            } else {
                changer(tableCourante.modifierImage(reference.id) { tournee })
            }
        }
    }

    /**
     * Retire l'image de sa cellule. Son fichier n'est pas effacé tout de suite : l'annulation doit
     * pouvoir la rendre. Le ménage se fait à la fermeture de la note (`NotesViewModel.menageImages`).
     */
    fun supprimerImage(id: String) {
        if (imageChoisie == id) imageChoisie = null
        changer(tableCourante.retirerImage(id))
    }

    fun celluleSous(position: Offset): Pair<Int, Int>? {
        val coordonnees = grille ?: return null
        if (!coordonnees.isAttached) return null
        val p = coordonnees.localToRoot(position)
        // Le tableau du moment : le geste qui appelle cette fonction garde celle du premier affichage.
        val t = tableCourante
        return bornes.entries.firstOrNull { (cle, r) -> cle.first < t.rowCount && cle.second < t.colCount && r.contains(p) }?.key
    }

    fun copier(r: CopieTableau.Rectangle) {
        val sous = CopieTableau.extraire(table, r)
        // Les images ne voyagent pas par le presse-papiers : on garde la copie pour le collage.
        CopieTableau.retenir(sous, protege)
        val presse = contexte.getSystemService(ClipboardManager::class.java) ?: return
        val copie = ClipData.newHtmlText("Tableau 36Note", CopieTableau.versTexte(sous), CopieTableau.versHtml(sous, ::couleurCss))
        // Android affiche ce qu'on vient de copier, et les claviers le gardent dans leur historique.
        if (protege) copie.description.extras = PersistableBundle().apply { putBoolean(COPIE_SENSIBLE, true) }
        presse.setPrimaryClip(copie)
        // Depuis Android 13, le système confirme lui-même la copie.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            Toast.makeText(contexte, "Copié : ${r.lignes} × ${r.colonnes}", Toast.LENGTH_SHORT).show()
        }
    }

    fun coller(r: CopieTableau.Rectangle) {
        val presse = contexte.getSystemService(ClipboardManager::class.java) ?: return
        val clip = presse.primaryClip?.takeIf { it.itemCount > 0 }
        /*
         * Une image dans le presse-papiers (« Copier l'image », capture d'écran) : elle va dans la
         * cellule (1.27). Seulement s'il n'y a pas de texte — une application qui copie du texte
         * peut y joindre une image, et c'est alors le texte qu'on veut, comme dans le navigateur.
         */
        val image = clip?.let { c -> (0 until c.itemCount).firstNotNullOfOrNull { c.getItemAt(it).uri } }
            ?.takeIf { uri ->
                clip.description.hasMimeType("image/*") ||
                    runCatching { contexte.contentResolver.getType(uri) }.getOrNull()?.startsWith("image/") == true
            }
        if (clip != null && image != null && (0 until clip.itemCount).all { clip.getItemAt(it).text.isNullOrBlank() }) {
            portee.launch {
                val reference = withContext(Dispatchers.IO) { ImageStore.enregistrer(contexte, image) }
                poserImage(r.l0, r.c0, reference)
            }
            return
        }
        val texte = clip?.getItemAt(0)?.coerceToText(contexte)?.toString()
        // Des cellules copiées ici avec leurs images : le collage les reprend, en copies.
        val riche = CopieTableau.copieCorrespondant(texte)?.takeIf { it.cellImages.isNotEmpty() }
        if (riche != null) {
            onCellSelection(null, TextRange.Zero)
            portee.launch {
                val copies = withContext(Dispatchers.IO) {
                    riche.copy(cellImages = riche.cellImages
                        .mapValues { (_, images) -> images.mapNotNull { ImageStore.dupliquer(contexte, it) } }
                        .filterValues { it.isNotEmpty() })
                }
                changer(CopieTableau.collerTableau(tableCourante, r.l0, r.c0, copies).first)
            }
            ancre = r.l0 to r.c0
            bout = (r.l0 + riche.rowCount - 1) to (r.c0 + riche.rows.maxOf { it.size } - 1)
            return
        }
        if (texte.isNullOrEmpty()) {
            Toast.makeText(contexte, "Rien à coller", Toast.LENGTH_SHORT).show()
            return
        }
        val cellules = CopieTableau.depuisTexte(texte) ?: listOf(listOf(texte.trimEnd('\n')))
        onCellSelection(null, TextRange.Zero)
        onChange(CopieTableau.coller(table, r.l0, r.c0, cellules))
        ancre = r.l0 to r.c0
        bout = (r.l0 + cellules.size - 1) to (r.c0 + cellules.maxOf { it.size } - 1)
    }

    /** Toute modification de structure : la cellule visée par la mise en forme ne désigne plus rien. */
    val changerStructure: (TableData) -> Unit = { nouvelle ->
        onCellSelection(null, TextRange.Zero)
        onChange(nouvelle)
    }

    /*
     * Appuyer sur une cellule en lecture ouvre l'édition.
     *
     * Avant, seul le **texte** d'une cellule réagissait : une cellule vide était une cible de
     * quelques pixels, et l'espace autour du mot ne faisait rien. On passe par `onTextClick`,
     * qui bascule l'éditeur, en retenant la cellule visée.
     */
    val ouvrirCellule: (Int, Int) -> Unit = { ligne, colonne ->
        celluleAOuvrir = TableData.cellKey(ligne, colonne)
        onTextClick?.invoke()
    }

    fun sortOn(column: Int) {
        // Les lignes changent de place : la cellule visée par la barre de mise en forme
        // ne désigne plus rien de fiable.
        onCellSelection(null, TextRange.Zero)
        val nextAscending = if (sortedColumn == column) !ascending else true
        sortedColumn = column
        ascending = nextAscending
        onChange(table.sortByColumn(column, nextAscending))
    }

    BoxWithConstraints(Modifier.fillMaxWidth()) {
        // Le tableau occupe toute la largeur disponible ; s'il ne tient pas,
        // les colonnes gardent leur largeur minimale et le tableau défile.
        val actionWidth = if (editing) ROW_ACTION_WIDTH + GUTTER_WIDTH else 0.dp
        val available = maxWidth - actionWidth - 8.dp
        val columns = table.colCount.coerceAtLeast(1)
        val cellWidth = maxOf(MIN_CELL_WIDTH, available / columns)
        /*
         * Largeur de chaque colonne : la largeur commune, élargie si une image de la colonne est
         * plus large (taille choisie jusqu'à l'origine, ou coin en cours de glissement).
         */
        val densite = LocalDensity.current.density
        val hauteurMax = LocalConfiguration.current.screenHeightDp * ImageRef.PART_HAUTEUR
        val base = (cellWidth - MARGE_CELLULE * 2).value
        val largeurImage: (ImageRef) -> Float = { ref ->
            tailleEnCours?.takeIf { it.first == ref.id }?.second ?: ref.largeurSurTelephone(base, hauteurMax, densite)
        }
        val largeurs = List(columns) { cellWidth }.toMutableList()
        table.cellImages.forEach { (cle, images) ->
            val colonne = TableData.parseKey(cle)?.second ?: return@forEach
            if (colonne !in largeurs.indices) return@forEach
            images.forEach { largeurs[colonne] = maxOf(largeurs[colonne], (largeurImage(it) + 0.5f).dp + MARGE_CELLULE * 2) }
        }
        val imagesCellules = ImagesDuTableau(
            base = base,
            hauteurMax = hauteurMax,
            largeur = largeurImage,
            choisie = imageChoisie,
            onToucher = { l, c, id -> if (editing) imageChoisie = if (imageChoisie == id) null else id else ouvrirCellule(l, c) },
            onGlisser = { id, largeur -> tailleEnCours = largeur?.let { id to it } },
            onTaille = { id, fraction -> changer(tableCourante.modifierImage(id) { it.copy(largeurTelephone = fraction.coerceAtLeast(0f)) }) },
            onPivoter = { ref, quarts -> pivoterImage(ref, quarts) },
            onSupprimer = { id -> supprimerImage(id) },
            onBornesChoisie = { id, r -> zoneImage.id = id; zoneImage.bornes = r }
        )
        val totalWidth = largeurs.fold(0.dp) { a, b -> a + b } + actionWidth
        val virtualize = table.rowCount > VIRTUALIZE_THRESHOLD

        Column(Modifier.fillMaxWidth()) {
            if (choix != null) {
                BarreChoix(
                    choix = choix,
                    accent = accent,
                    peutColler = editing,
                    onCopier = { copier(choix) },
                    onColler = { coller(choix) },
                    onImage = { choisirImage(choix.l0, choix.c0) },
                    onTout = {
                        ancre = 0 to 0
                        bout = (table.rowCount - 1) to (table.colCount - 1)
                    },
                    onFermer = { ancre = null; bout = null }
                )
            }
            Column(
                Modifier
                    .horizontalScroll(scrollState)
                    .border(1.dp, borderColor, RoundedCornerShape(10.dp))
                    .padding(2.dp)
                    .onGloballyPositioned { grille = it }
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            val appui = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                            val cellule = celluleSous(appui.position) ?: return@awaitEachGesture
                            /*
                             * Un appui sur l'image choisie (un coin à attraper, sa croix) est un geste
                             * sur l'image, jamais le second d'un double appui : la toucher pour la
                             * choisir puis attraper un coin aussitôt choisissait la cellule et
                             * avalait le glissement. Le compteur repart à zéro.
                             */
                            val surImage = imageChoisie?.let { id ->
                                val r = zoneImage.bornes
                                val g = grille
                                zoneImage.id == id && r != null && g != null && g.isAttached && r.contains(g.localToRoot(appui.position))
                            } == true
                            if (surImage) {
                                dernierAppui.temps = 0L
                                dernierAppui.cellule = null
                                return@awaitEachGesture
                            }
                            val double = dernierAppui.cellule == cellule && appui.uptimeMillis - dernierAppui.temps < DOUBLE_APPUI_MS
                            // Après un double appui, le compteur repart : un troisième appui n'en est pas un second.
                            dernierAppui.temps = if (double) 0L else appui.uptimeMillis
                            dernierAppui.cellule = cellule
                            if (!double && ancre == null) return@awaitEachGesture
                            appui.consume()
                            if (double) {
                                ancre = cellule
                                bout = cellule
                                focusManager.clearFocus()
                            } else {
                                bout = cellule
                            }
                            while (true) {
                                val evenement = awaitPointerEvent(PointerEventPass.Initial)
                                val doigt = evenement.changes.firstOrNull { it.id == appui.id } ?: break
                                if (!doigt.pressed) {
                                    doigt.consume()
                                    break
                                }
                                celluleSous(doigt.position)?.let { bout = it }
                                doigt.consume()
                            }
                        }
                    }
            ) {
                if (editing) {
                    ColumnToolsRow(
                        table = table,
                        largeurs = largeurs,
                        sortedColumn = sortedColumn,
                        ascending = ascending,
                        onSort = { sortOn(it) },
                        onRemoveColumn = { changerStructure(table.removeColumn(it)) },
                        onInsertColumn = { changerStructure(table.insertColumn(it)) }
                    )
                }

                if (virtualize) {
                    // L'en-tête reste visible au-dessus de la zone qui défile :
                    // c'est lui qui porte le tri.
                    val dataStart = if (table.headerRow) 1 else 0
                    if (table.headerRow) {
                        TableRow(
                            table = table,
                            rowIndex = 0,
                            editing = editing,
                            largeurs = largeurs,
                            images = imagesCellules,
                            borderColor = borderColor,
                            headerBackground = headerBackground,
                            sortedColumn = sortedColumn,
                            ascending = ascending,
                            onChange = onChange,
                            onSort = { sortOn(it) },
                            onCellTap = ouvrirCellule,
                            celluleAOuvrir = celluleAOuvrir,
                            onCelluleOuverte = { celluleAOuvrir = null },
                            onCellSelection = suivreSelection,
                            onStructure = changerStructure,
                            choix = choix,
                            teinteChoix = teinteChoix,
                            onBornes = { l, c, r -> bornes[l to c] = r }
                        )
                    }

                    // Seules les lignes visibles sont construites
                    LazyColumn(
                        modifier = Modifier
                            .width(totalWidth)
                            .height(VIRTUAL_VIEWPORT_HEIGHT)
                    ) {
                        items(count = table.rowCount - dataStart, key = { it }) { offset ->
                            TableRow(
                                table = table,
                                rowIndex = offset + dataStart,
                                editing = editing,
                                largeurs = largeurs,
                                images = imagesCellules,
                                borderColor = borderColor,
                                headerBackground = headerBackground,
                                sortedColumn = sortedColumn,
                                ascending = ascending,
                                onChange = onChange,
                                onSort = { sortOn(it) },
                                onCellTap = ouvrirCellule,
                                celluleAOuvrir = celluleAOuvrir,
                                onCelluleOuverte = { celluleAOuvrir = null },
                                onCellSelection = suivreSelection,
                                onStructure = changerStructure,
                                choix = choix,
                                teinteChoix = teinteChoix,
                                onBornes = { l, c, r -> bornes[l to c] = r }
                            )
                        }
                    }
                } else {
                    table.rows.indices.forEach { rowIndex ->
                        TableRow(
                            table = table,
                            rowIndex = rowIndex,
                            editing = editing,
                            largeurs = largeurs,
                            images = imagesCellules,
                            borderColor = borderColor,
                            headerBackground = headerBackground,
                            sortedColumn = sortedColumn,
                            ascending = ascending,
                            onChange = onChange,
                            onSort = { sortOn(it) },
                            onCellTap = ouvrirCellule,
                            celluleAOuvrir = celluleAOuvrir,
                            onCelluleOuverte = { celluleAOuvrir = null },
                            onCellSelection = suivreSelection,
                            onStructure = changerStructure,
                            choix = choix,
                            teinteChoix = teinteChoix,
                            onBornes = { l, c, r -> bornes[l to c] = r }
                        )
                    }
                }
            }

            val hint = when {
                virtualize && !editing ->
                    "${table.rowCount} lignes — appuyez sur un titre de colonne pour trier"

                virtualize -> "${table.rowCount} lignes — le tableau défile à l'intérieur"
                !editing && table.headerRow && table.rowCount > 2 ->
                    "Appuyez sur un titre de colonne pour trier"

                else -> null
            }
            if (hint != null) {
                Text(
                    hint,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 4.dp)
                )
            }

            if (editing) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.padding(top = 6.dp)
                ) {
                    OutlinedButton(onClick = { onChange(table.addRow()) }) { Text("+ Ligne") }
                    OutlinedButton(onClick = { onChange(table.addColumn()) }) { Text("+ Colonne") }
                    Text(
                        "${table.rowCount} × ${table.colCount}",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        }
    }
}

/** Deux appuis sur la même cellule en moins de ce délai : on la choisit pour la copier. */
private const val DOUBLE_APPUI_MS = 400L

/** Bornes de l'image de cellule choisie, dans la racine, gardées hors des recompositions. */
private class ZoneImageChoisie {
    var id: String? = null
    var bornes: Rect? = null
}

/** Mémoire du dernier appui, gardée hors des recompositions. */
private class DernierAppui {
    var temps = 0L
    var cellule: Pair<Int, Int>? = null
}

/** Teinte CSS d'une couleur de la palette, pour le `<table>` copié. */
private fun couleurCss(index: Int): String =
    "#%06X".format(Palette.accent(index).toArgb() and 0xFFFFFF)

/** Bandeau du choix de cellules : taille, Copier, Coller, Tout, et sortie du choix. */
@Composable
private fun BarreChoix(
    choix: CopieTableau.Rectangle,
    accent: Color,
    peutColler: Boolean,
    onCopier: () -> Unit,
    onColler: () -> Unit,
    onImage: () -> Unit,
    onTout: () -> Unit,
    onFermer: () -> Unit
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 4.dp)
            .background(accent.copy(alpha = 0.15f), RoundedCornerShape(8.dp))
            .padding(horizontal = 6.dp)
    ) {
        Text(
            if (choix.cellules == 1) "1 cellule" else "${choix.lignes} × ${choix.colonnes}",
            style = MaterialTheme.typography.labelMedium,
            modifier = Modifier.weight(1f)
        )
        TextButton(onClick = onCopier) { Text("Copier") }
        if (peutColler) TextButton(onClick = onColler) { Text("Coller") }
        // Une image dans la cellule (en haut à gauche du choix), sous son texte (1.27).
        if (peutColler) TextButton(onClick = onImage) { Text("Image") }
        TextButton(onClick = onTout) { Text("Tout") }
        IconButton(onClick = onFermer, modifier = Modifier.size(32.dp)) {
            Icon(Icons.Default.Close, contentDescription = "Fermer le choix de cellules", modifier = Modifier.size(16.dp))
        }
    }
}

/**
 * Un « + » d'insertion : un disque plein, posé **à cheval** sur la ligne qui sépare deux lignes
 * ou deux colonnes du tableau.
 *
 * Il ne capte pas lui-même le toucher. Un disque à cheval déborde de son parent, et Compose ne
 * livre le toucher qu'à l'intérieur des limites du parent : la moitié qui dépasse serait morte.
 * Ce sont donc les **zones** de part et d'autre de la séparation qui réagissent — et toutes deux
 * insèrent au même endroit, celui que le « + » désigne.
 */
@Composable
private fun PlusInsertion(modifier: Modifier = Modifier) {
    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .size(PLUS_SIZE)
            .background(MaterialTheme.colorScheme.primary, CircleShape)
    ) {
        Icon(
            Icons.Default.Add,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onPrimary,
            modifier = Modifier.size(14.dp)
        )
    }
}

/**
 * Bandeau d'outils des colonnes, en édition : tri et suppression au centre de chaque colonne,
 * et un « + » sur chaque séparation pour insérer une colonne **entre** les deux.
 */
@Composable
private fun ColumnToolsRow(
    table: TableData,
    largeurs: List<Dp>,
    sortedColumn: Int,
    ascending: Boolean,
    onSort: (Int) -> Unit,
    onRemoveColumn: (Int) -> Unit,
    onInsertColumn: (Int) -> Unit
) {
    Row(Modifier.height(TOOLS_HEIGHT)) {
        // La marge de gauche prolonge la zone du « + » posé avant la première colonne.
        Box(
            Modifier
                .width(GUTTER_WIDTH)
                .fillMaxHeight()
                .clickable { onInsertColumn(0) }
                .semantics { contentDescription = "Insérer une colonne au début" }
        )
        repeat(table.colCount) { column ->
            Box(
                modifier = Modifier
                    .width(largeurs.getOrElse(column) { largeurs.lastOrNull() ?: MIN_CELL_WIDTH })
                    .fillMaxHeight()
            ) {
                // Moitié gauche : insérer avant cette colonne. Moitié droite : après.
                Row(Modifier.fillMaxSize()) {
                    Box(
                        Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clickable { onInsertColumn(column) }
                            .semantics { contentDescription = "Insérer une colonne avant la colonne ${column + 1}" }
                    )
                    Box(
                        Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clickable { onInsertColumn(column + 1) }
                            .semantics { contentDescription = "Insérer une colonne après la colonne ${column + 1}" }
                    )
                }
                Row(
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.align(Alignment.Center)
                ) {
                    IconButton(onClick = { onSort(column) }, modifier = Modifier.size(24.dp)) {
                        Icon(
                            imageVector = when {
                                sortedColumn != column -> Icons.Default.SwapVert
                                ascending -> Icons.Default.ArrowUpward
                                else -> Icons.Default.ArrowDownward
                            },
                            contentDescription = "Trier la colonne ${column + 1}",
                            modifier = Modifier.size(14.dp)
                        )
                    }
                    IconButton(
                        onClick = { onRemoveColumn(column) },
                        enabled = table.colCount > 1,
                        modifier = Modifier.size(24.dp)
                    ) {
                        Icon(
                            Icons.Default.Close,
                            contentDescription = "Supprimer la colonne ${column + 1}",
                            modifier = Modifier.size(14.dp)
                        )
                    }
                }
                if (column == 0) {
                    PlusInsertion(Modifier.align(Alignment.CenterStart).offset(x = -PLUS_SIZE / 2))
                }
                // Pas de « + » après la dernière colonne : il déborderait du cadre, et le bouton
                // « + Colonne » fait déjà cet ajout.
                if (column < table.colCount - 1) {
                    PlusInsertion(Modifier.align(Alignment.CenterEnd).offset(x = PLUS_SIZE / 2))
                }
            }
        }
        Box(
            Modifier
                .width(ROW_ACTION_WIDTH)
                .fillMaxHeight()
                .clickable { onInsertColumn(table.colCount) }
        )
    }
}

@Composable
private fun TableRow(
    table: TableData,
    rowIndex: Int,
    editing: Boolean,
    largeurs: List<Dp>,
    images: ImagesDuTableau,
    borderColor: Color,
    headerBackground: Color,
    sortedColumn: Int,
    ascending: Boolean,
    onChange: (TableData) -> Unit,
    onSort: (Int) -> Unit,
    onCellTap: (Int, Int) -> Unit,
    celluleAOuvrir: String?,
    onCelluleOuverte: () -> Unit,
    onCellSelection: (cellKey: String?, selection: TextRange) -> Unit,
    onStructure: (TableData) -> Unit,
    choix: CopieTableau.Rectangle? = null,
    teinteChoix: Color = Color.Transparent,
    onBornes: (Int, Int, Rect) -> Unit = { _, _, _ -> }
) {
    val row = table.rows.getOrNull(rowIndex) ?: return
    val isHeader = table.headerRow && rowIndex == 0

    Row(
        verticalAlignment = Alignment.CenterVertically,
        // Hauteur commune : la marge de gauche doit mesurer exactement la hauteur de la ligne
        // pour que sa moitié basse tombe sur la séparation avec la ligne suivante.
        modifier = if (editing) Modifier.height(IntrinsicSize.Min) else Modifier
    ) {
        if (editing) {
            /*
             * Marge de gauche : le « + » est dessiné sur la séparation du BAS de la ligne.
             *
             * Dessiné en bas et non en haut, parce que la ligne suivante est dessinée après
             * celle-ci : sa marge, vide et transparente, laisse voir le disque qui y déborde.
             * Dessiné en haut, le premier disque d'une liste qui défile serait coupé par le
             * bord de la zone de défilement.
             */
            Box(
                Modifier
                    .width(GUTTER_WIDTH)
                    .fillMaxHeight()
            ) {
                Column(Modifier.fillMaxSize()) {
                    Box(
                        Modifier
                            .weight(1f)
                            .fillMaxWidth()
                            .clickable(enabled = table.peutInsererAuDessus(rowIndex)) {
                                onStructure(table.insertRow(rowIndex))
                            }
                            .semantics { contentDescription = "Insérer une ligne avant la ligne ${rowIndex + 1}" }
                    )
                    Box(
                        Modifier
                            .weight(1f)
                            .fillMaxWidth()
                            .clickable { onStructure(table.insertRow(rowIndex + 1)) }
                            .semantics { contentDescription = "Insérer une ligne après la ligne ${rowIndex + 1}" }
                    )
                }
                if (rowIndex == 0 && table.peutInsererAuDessus(0)) {
                    PlusInsertion(Modifier.align(Alignment.TopCenter).offset(y = -PLUS_SIZE / 2))
                }
                if (rowIndex < table.rowCount - 1) {
                    PlusInsertion(Modifier.align(Alignment.BottomCenter).offset(y = PLUS_SIZE / 2))
                }
            }
        }
        row.forEachIndexed { colIndex, cell ->
            Box(
                modifier = Modifier
                    .width(largeurs.getOrElse(colIndex) { largeurs.lastOrNull() ?: MIN_CELL_WIDTH })
                    .heightIn(min = ROW_HEIGHT)
                    .border(0.5.dp, borderColor)
                    .background(if (isHeader) headerBackground else Color.Transparent)
                    .background(if (choix?.contient(rowIndex, colIndex) == true) teinteChoix else Color.Transparent)
                    .onGloballyPositioned { onBornes(rowIndex, colIndex, it.boundsInRoot()) }
                    .then(
                        when {
                            // En lecture, appuyer sur un titre de colonne trie le tableau : c'est
                            // un geste documenté, on ne le détourne pas.
                            isHeader && !editing -> Modifier.clickable { onSort(colIndex) }
                            // Sur une cellule de données, c'est TOUTE la case qui ouvre l'édition,
                            // pas seulement le mot qu'elle contient.
                            !editing -> Modifier.clickable { onCellTap(rowIndex, colIndex) }
                            else -> Modifier
                        }
                    )
                    .padding(horizontal = MARGE_CELLULE, vertical = 6.dp),
                contentAlignment = Alignment.CenterStart
            ) {
              Column {
                when {
                    editing -> StyledCellField(
                        table = table,
                        rowIndex = rowIndex,
                        colIndex = colIndex,
                        isHeader = isHeader,
                        demanderFocus = celluleAOuvrir == TableData.cellKey(rowIndex, colIndex),
                        onFocusDonne = onCelluleOuverte,
                        onChange = onChange,
                        onCellSelection = onCellSelection
                    )

                    isHeader -> Row(verticalAlignment = Alignment.CenterVertically) {
                        LinkifiedText(
                            text = cell.ifBlank { " " },
                            style = MaterialTheme.typography.bodyMedium.copy(
                                fontWeight = FontWeight.SemiBold
                            ),
                            spans = table.spansAt(rowIndex, colIndex)
                        )
                        if (sortedColumn == colIndex) {
                            Icon(
                                if (ascending) Icons.Default.ArrowUpward else Icons.Default.ArrowDownward,
                                contentDescription = null,
                                modifier = Modifier
                                    .padding(start = 2.dp)
                                    .size(12.dp)
                            )
                        }
                    }

                    else -> LinkifiedText(
                        text = cell.ifBlank { " " },
                        style = MaterialTheme.typography.bodyMedium,
                        spans = table.spansAt(rowIndex, colIndex),
                        // Un appui sur le texte ouvre l'édition de CETTE cellule — sauf s'il
                        // tombe sur un lien, que `LinkifiedText` ouvre alors lui-même.
                        onTextClick = { onCellTap(rowIndex, colIndex) }
                    )
                }
                // Images de la cellule, sous son texte, dans l'ordre (D-064).
                table.imagesAt(rowIndex, colIndex).forEach { reference ->
                    androidx.compose.runtime.key(reference.id) {
                        ImageCellule(
                            reference = reference,
                            largeur = images.largeur(reference),
                            base = images.base,
                            hauteurMax = images.hauteurMax,
                            editing = editing,
                            choisie = images.choisie == reference.id,
                            accent = MaterialTheme.colorScheme.primary,
                            onToucher = { images.onToucher(rowIndex, colIndex, reference.id) },
                            onGlisser = { images.onGlisser(reference.id, it) },
                            onTaille = { images.onTaille(reference.id, it) },
                            onPivoter = { images.onPivoter(reference, it) },
                            onSupprimer = { images.onSupprimer(reference.id) },
                            onBornes = { images.onBornesChoisie(reference.id, it) }
                        )
                    }
                }
              }
            }
        }

        if (editing) {
            IconButton(
                onClick = { onStructure(table.removeRow(rowIndex)) },
                enabled = table.rowCount > 1,
                modifier = Modifier.size(ROW_ACTION_WIDTH)
            ) {
                Icon(
                    Icons.Default.Close,
                    contentDescription = "Supprimer la ligne ${rowIndex + 1}",
                    modifier = Modifier.size(14.dp)
                )
            }
        }
    }
}

/**
 * Cellule en cours d'édition : elle affiche les couleurs et tailles choisies et signale
 * la portion sélectionnée, pour que la barre de mise en forme sache sur quoi agir.
 */
@Composable
private fun StyledCellField(
    table: TableData,
    rowIndex: Int,
    colIndex: Int,
    isHeader: Boolean,
    demanderFocus: Boolean,
    onFocusDonne: () -> Unit,
    onChange: (TableData) -> Unit,
    onCellSelection: (cellKey: String?, selection: TextRange) -> Unit
) {
    val text = table.rows.getOrNull(rowIndex)?.getOrNull(colIndex).orEmpty()
    val focus = remember { FocusRequester() }

    /*
     * La cellule qu'on vient de toucher reçoit le curseur, placé en fin de texte.
     *
     * Une courte attente est nécessaire : au moment où la bascule en édition recompose le
     * tableau, le champ n'est pas encore attaché, et une demande de focus immédiate est
     * ignorée sans erreur — on se retrouverait en édition sans curseur nulle part.
     */
    LaunchedEffect(demanderFocus) {
        if (!demanderFocus) return@LaunchedEffect
        kotlinx.coroutines.delay(60)
        runCatching { focus.requestFocus() }
        onFocusDonne()
    }
    val key = TableData.cellKey(rowIndex, colIndex)
    val spans = table.spansAt(rowIndex, colIndex)

    var field by remember(key) { mutableStateOf(TextFieldValue(text, TextRange(text.length))) }

    // Le texte peut changer sans passer par le clavier (tri, annulation). Dans la composition, pas
    // dans un effet : celui-ci arriverait après la frappe suivante et la remettrait en arrière.
    if (text != field.text) {
        field = TextFieldValue(text, TextRange(field.selection.start.coerceIn(0, text.length)))
    }

    BasicTextField(
        value = field,
        onValueChange = { updated ->
            field = updated
            onCellSelection(key, updated.selection)
            if (updated.text != text) onChange(table.setCell(rowIndex, colIndex, updated.text))
        },
        textStyle = MaterialTheme.typography.bodyMedium.copy(
            color = MaterialTheme.colorScheme.onSurface,
            fontWeight = if (isHeader) FontWeight.SemiBold else FontWeight.Normal
        ),
        visualTransformation = SpanVisualTransformation(spans),
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        modifier = Modifier
            .fillMaxWidth()
            .focusRequester(focus)
            .onFocusChanged { state -> if (state.isFocused) onCellSelection(key, field.selection) }
    )
}

/** Ce que les lignes du tableau savent des images de cellules (1.27, D-064). */
internal class ImagesDuTableau(
    /** Largeur de base d'une colonne, sans ses marges, en dp. */
    val base: Float,
    val hauteurMax: Float,
    /** Largeur affichée d'une image, en dp (geste en cours compris). */
    val largeur: (ImageRef) -> Float,
    val choisie: String?,
    val onToucher: (ligne: Int, colonne: Int, id: String) -> Unit,
    val onGlisser: (id: String, largeur: Float?) -> Unit,
    val onTaille: (id: String, fraction: Float) -> Unit,
    val onPivoter: (ImageRef, Int) -> Unit,
    val onSupprimer: (id: String) -> Unit,
    /** Bornes (racine) de l'image choisie, pour que ses coins ne comptent pas en double appui. */
    val onBornesChoisie: (id: String, bornes: Rect) -> Unit = { _, _ -> }
)
