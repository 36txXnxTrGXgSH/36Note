package com.note36.app.ui.editor

import com.note36.app.ui.theme.Note36Zone
import com.note36.app.data.Alignement
import com.note36.app.data.PageWord
import com.note36.app.data.TAILLES_POINTS
import androidx.compose.ui.graphics.luminance
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Redo
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.HourglassBottom
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import android.widget.Toast
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.AlertDialog
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import com.note36.app.data.Block
import com.note36.app.data.Attribut
import com.note36.app.data.MenuStyles
import com.note36.app.data.BlockType
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import com.note36.app.data.TextStyles
import com.note36.app.data.titreBorne
import com.note36.app.data.exchange.CsvSupport
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.HtmlSupport
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.common.ColorPickerDialog
import com.note36.app.ui.common.ConfirmDialog
import com.note36.app.ui.common.CreatePasswordDialog
import com.note36.app.ui.common.ExpiryDialog
import com.note36.app.ui.common.LockFlow
import com.note36.app.ui.common.messageProtegePar
import com.note36.app.ui.common.messageSansProtection
import com.note36.app.ui.common.UnlockDialog
import com.note36.app.ui.common.findUrls
import com.note36.app.ui.common.openLink
import com.note36.app.ui.theme.Palette as ColorPalette
import com.note36.app.util.Biometrics
import com.note36.app.util.Expiry
import com.note36.app.data.ImageStore
import com.note36.app.util.AppForeground
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Identifiant du champ titre dans l'historique d'annulation. */
private const val TITLE_FIELD = "__title__"

/** Nombre maximal de cellules inspectées à la recherche de liens. */
private const val MAX_SCANNED_CELLS = 400

private enum class EditorDialog { COLOR, TIMER, DELETE, PROTECT, UNPROTECT, UNLOCK, TABLE, RECHERCHE }

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun NoteEditorScreen(viewModel: NotesViewModel, noteId: String, activity: FragmentActivity?) {
    val all by viewModel.items.collectAsState()
    val note = all.firstOrNull { it.id == noteId }
    if (note == null) {
        LaunchedEffect(noteId) { viewModel.closeNote() }
        return
    }

    val accent = ColorPalette.accent(note.colorIndex)
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }

    val locked = viewModel.isLocked(note)
    var editing by remember(noteId) { mutableStateOf(false) }
    var title by remember(noteId, locked) { mutableStateOf(note.title) }
    var blocks by remember(noteId, locked) { mutableStateOf(viewModel.blocksOf(note).orEmpty()) }
    var dialog by remember { mutableStateOf<EditorDialog?>(null) }

    /*
     * La vue « Word » est la seule depuis la 1.17 : la vue par blocs a été retirée à la demande.
     * `focusDemande` : paragraphe et position où replacer le curseur après une opération qui
     * déplace le texte (fusion de deux paragraphes, conversion en liste…).
     */
    var focusDemande by remember(noteId) { mutableStateOf<Pair<String, Int>?>(null) }
    val monoPage by viewModel.wordMono.collectAsState()
    val nuitPage by viewModel.wordNuit.collectAsState()
    val pageSombre = nuitPage ?: (MaterialTheme.colorScheme.surface.luminance() < 0.5f)
    var showShareMenu by remember { mutableStateOf(false) }
    var unlockError by remember { mutableStateOf<String?>(null) }

    // Bloc et portion de texte en cours d'édition, pour la barre de mise en forme
    var activeBlockId by remember(noteId) { mutableStateOf<String?>(null) }
    var activeCellKey by remember(noteId) { mutableStateOf<String?>(null) }
    var activeSelection by remember(noteId) { mutableStateOf(TextRange.Zero) }
    var imageErreur by remember { mutableStateOf<String?>(null) }

    val history = remember(noteId, locked) { EditorHistory(EditorSnapshot(note.title, blocks)) }

    /*
     * Une note ouverte peut recevoir du contenu d'ailleurs : un partage vers cette note, une
     * modification depuis le PC ou le widget. Sans relecture, l'écran garderait l'ancienne version,
     * et la première frappe (ou « Annuler ») l'enregistrerait par-dessus.
     *
     * On retient donc ce que **cet écran** a lu ou écrit en dernier : tout autre contenu vient
     * d'ailleurs et s'adopte, même en pleine modification. Chaque frappe étant déjà enregistrée,
     * adopter la version de la base ne perd rien.
     */
    var connu by remember(noteId, locked) { mutableStateOf(EditorSnapshot(note.title, blocks)) }

    LaunchedEffect(note, locked) {
        if (locked) return@LaunchedEffect
        // La base elle-même : « note » peut avoir une frappe de retard.
        val actuelle = viewModel.find(noteId) ?: return@LaunchedEffect
        val frais = EditorSnapshot(actuelle.title, viewModel.blocksOf(actuelle) ?: return@LaunchedEffect)
        if (frais == connu) return@LaunchedEffect
        connu = frais
        title = frais.title
        blocks = frais.blocks
        history.repartir(frais)
    }

    fun enregistrer(etat: EditorSnapshot) {
        connu = etat
        title = etat.title
        blocks = etat.blocks
        viewModel.rename(noteId, etat.title)
        viewModel.updateBlocks(noteId, etat.blocks)
    }

    fun commit(updated: List<Block>, touchedBlockId: String? = null) {
        connu = connu.copy(blocks = updated)
        blocks = updated
        viewModel.updateBlocks(noteId, updated)
        history.record(EditorSnapshot(title, updated), System.currentTimeMillis(), touchedBlockId)
    }

    /**
     * Portion visée par la barre de mise en forme, pour le bloc ou la cellule en cours.
     *
     * La décision elle-même vit dans [TextStyles.cible] : elle est testée là-bas, ce qu'on ne
     * saurait pas faire d'une fonction enfermée dans un composable.
     */
    fun cibleDuStyle(texte: String, spans: List<StyleSpan>, reset: Boolean): IntRange? =
        TextStyles.cible(
            longueur = texte.length,
            debut = activeSelection.min,
            fin = activeSelection.max,
            spans = spans,
            effacer = reset
        )

    /**
     * Les blocs après une mise en forme de la portion visée par [cibleDuStyle], ou `null` s'il n'y
     * a rien à faire. [styleSelection] l'enregistre ; « Effacer les styles » l'enchaîne avec le
     * retrait du style de paragraphe, en une seule étape d'annulation.
     */
    fun calculerStyle(
        colorIndex: Int?,
        sizeStep: Int?,
        reset: Boolean = false,
        attribut: Attribut? = null,
        surligneur: Int? = null,
        retirerSurligneur: Boolean = false,
        taillePt: Int? = null
    ): List<Block>? {
        val blockId = activeBlockId ?: return null
        val block = blocks.firstOrNull { it.id == blockId } ?: return null

        // Cellule de tableau : la mise en forme est portée par la cellule elle-même
        val cellKey = activeCellKey
        if (block.type == BlockType.TABLE && cellKey != null) {
            val table = block.table ?: return null
            val (row, col) = TableData.parseKey(cellKey) ?: return null
            // La cellule visée a pu disparaître entre-temps (tri, ligne ou colonne supprimée)
            if (row !in table.rows.indices || col !in 0 until table.colCount) return null
            val text = table.rows[row].getOrElse(col) { "" }
            val current = table.spansAt(row, col)
            val cible = cibleDuStyle(text, current, reset) ?: return null
            val start = cible.first
            val end = cible.last
            if (end <= start) return null

            val spans = when {
                reset -> TextStyles.clear(current, start, end)
                attribut != null -> TextStyles.basculer(current, start, end, attribut)
                else -> TextStyles.apply(
                    current, start, end, colorIndex, sizeStep,
                    surligneur = surligneur, retirerSurligneur = retirerSurligneur, taillePt = taillePt
                )
            }

            return blocks.map {
                if (it.id == blockId) it.copy(table = table.setCellSpans(row, col, spans)) else it
            }
        }
        val cible = cibleDuStyle(block.text, block.spans, reset) ?: return null
        val start = cible.first
        val end = cible.last
        if (end <= start) return null

        val spans = when {
            reset -> TextStyles.clear(block.spans, start, end)
            attribut != null -> TextStyles.basculer(block.spans, start, end, attribut)
            else -> TextStyles.apply(
                block.spans, start, end, colorIndex, sizeStep,
                surligneur = surligneur, retirerSurligneur = retirerSurligneur, taillePt = taillePt
            )
        }
        return blocks.map { if (it.id == blockId) it.copy(spans = spans) else it }
    }

    /** Applique une mise en forme à la portion visée par [cibleDuStyle]. */
    fun styleSelection(
        colorIndex: Int?,
        sizeStep: Int?,
        reset: Boolean = false,
        attribut: Attribut? = null,
        surligneur: Int? = null,
        retirerSurligneur: Boolean = false,
        taillePt: Int? = null
    ) {
        calculerStyle(colorIndex, sizeStep, reset, attribut, surligneur, retirerSurligneur, taillePt)?.let { commit(it) }
    }

    /*
     * Sélecteur d'image.
     *
     * `PickVisualMedia` plutôt qu'un `GetContent` sur le type image : il ouvre le sélecteur
     * du système, qui **ne demande aucune permission** — l'application ne reçoit qu'une URI sur
     * l'image choisie, jamais l'accès à la galerie. 36Note n'a ainsi toujours aucune permission
     * de stockage.
     *
     * L'enregistrement (déchiffrement, redimensionnement, chiffrement) part sur un fil d'entrées
     * -sorties : une photo de 12 mégapixels met une bonne seconde à être réduite, et la faire
     * sur le fil principal figerait l'éditeur juste après le choix.
     */
    var imageEnCours by remember { mutableStateOf(false) }
    val selecteurImage = rememberLauncherForActivityResult(
        ActivityResultContracts.PickVisualMedia()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        imageEnCours = true
        scope.launch {
            val reference = withContext(Dispatchers.IO) { ImageStore.enregistrer(context, uri) }
            imageEnCours = false
            if (reference == null) {
                imageErreur = "Image illisible : format inconnu ou fichier abîmé."
            } else {
                val image = Block(type = BlockType.IMAGE, image = reference)
                commit(PageWord.insererSousLeCurseur(blocks, activeBlockId, activeSelection.max, image))
                editing = true
            }
        }
    }

    val keyboardVisible = WindowInsets.isImeVisible

    // Recherche des liens : uniquement en lecture, et bornée pour ne pas balayer
    // des milliers de cellules à chaque frappe dans un grand tableau.
    val detectedLinks = remember(blocks, editing) {
        if (editing) {
            emptyList()
        } else {
            val cells = blocks.asSequence()
                .mapNotNull { it.table }
                .flatMap { it.rows.asSequence().flatten() }
                .take(MAX_SCANNED_CELLS)
            // Seulement les adresses web : e-mails et numéros restent cliquables dans le texte,
            // mais la liste ne doit montrer que des liens à ouvrir dans le navigateur.
            (blocks.asSequence().flatMap { findUrls(it.text).asSequence() } +
                cells.flatMap { findUrls(it).asSequence() })
                .distinct()
                .take(50)
                .toList()
        }
    }

    fun choisirImage() {
        selecteurImage.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        AppForeground.expectExternalActivity()
    }

    /** Bloc où se trouve le curseur, s'il est de texte ou de liste. */
    fun blocActif(): Block? = blocks.firstOrNull { it.id == activeBlockId && it.type != BlockType.TABLE && it.type != BlockType.IMAGE }

    /**
     * Pose un style de paragraphe (ou l'enlève), puis remet le curseur au même endroit du texte :
     * le bloc a pu être coupé et réuni à un bloc de code voisin ([PageWord.positionGlobale]).
     */
    fun changerStyleParagraphe(calcul: (List<Block>, Block) -> List<Block>, base: List<Block> = blocks): Boolean {
        val actif = base.firstOrNull { it.id == activeBlockId && it.type != BlockType.TABLE && it.type != BlockType.IMAGE }
            ?: return false
        val position = PageWord.positionGlobale(base, actif.id, activeSelection.min)
        val apres = calcul(base, actif)
        if (apres == blocks) return false
        commit(apres)
        focusDemande = position?.let { PageWord.depuisPositionGlobale(apres, it) }
        return true
    }

    /** Une entrée du menu « Styles » (1.27, D-061). */
    fun appliquerStyleMenu(style: MenuStyles.Style, etat: MenuStyles.EtatStyles) {
        when (style) {
            MenuStyles.Style.CODE_EN_LIGNE -> styleSelection(colorIndex = null, sizeStep = null, attribut = Attribut.CODE)
            MenuStyles.Style.MACHINE_A_ECRIRE -> styleSelection(colorIndex = null, sizeStep = null, attribut = Attribut.MONO)
            MenuStyles.Style.MAJUSCULES -> styleSelection(colorIndex = null, sizeStep = null, attribut = Attribut.MAJUSCULES)
            MenuStyles.Style.SURLIGNEUR ->
                if (etat.surligneur) styleSelection(colorIndex = null, sizeStep = null, retirerSurligneur = true)
                else styleSelection(colorIndex = null, sizeStep = null, surligneur = MenuStyles.TEINTE_SURLIGNEUR)
            MenuStyles.Style.PETIT -> styleSelection(colorIndex = null, sizeStep = if (etat.petit) 0 else MenuStyles.CRAN_PETIT)
            MenuStyles.Style.CHAPEAU, MenuStyles.Style.BLOC_DE_CODE -> {
                val valeur = if (style == MenuStyles.Style.CHAPEAU) Block.STYLE_CHAPEAU else Block.STYLE_CODE
                if (!changerStyleParagraphe({ liste, actif -> PageWord.basculerStyle(liste, actif.id, activeSelection.min, activeSelection.max, valeur) })) {
                    if (blocActif() == null) scope.launch { snackbar.showSnackbar("Placez le curseur dans un paragraphe.") }
                }
            }
            MenuStyles.Style.EFFACER -> {
                // La mise en forme des caractères, puis le style de paragraphe : une seule étape.
                val caracteres = calculerStyle(colorIndex = null, sizeStep = null, reset = true) ?: blocks
                if (!changerStyleParagraphe({ liste, actif -> PageWord.definirStyle(liste, actif.id, activeSelection.min, activeSelection.max, null) }, caracteres) &&
                    caracteres != blocks
                ) {
                    commit(caracteres)
                }
            }
        }
    }

    Scaffold(
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
          Column {
            TopAppBar(
                title = {
                    Text(
                        title.ifBlank { "Note" },
                        maxLines = 1,
                        style = MaterialTheme.typography.titleMedium
                    )
                },
                navigationIcon = {
                    IconButton(onClick = { viewModel.closeNote() }) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Retour")
                    }
                },
                actions = {
                    if (editing && !locked) {
                        IconButton(
                            onClick = { history.undo()?.let { enregistrer(it) } },
                            enabled = history.canUndo
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Undo, contentDescription = "Annuler")
                        }
                        IconButton(
                            onClick = { history.redo()?.let { enregistrer(it) } },
                            enabled = history.canRedo
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Redo, contentDescription = "Rétablir")
                        }
                    }
                    if (!locked) {
                        IconButton(onClick = { editing = !editing }) {
                            Icon(
                                if (editing) Icons.Default.Visibility else Icons.Default.Edit,
                                contentDescription = if (editing) "Aperçu" else "Modifier"
                            )
                        }
                    }
                    if (!editing) {
                        IconButton(onClick = { dialog = EditorDialog.COLOR }) {
                            Icon(Icons.Default.Palette, contentDescription = "Couleur", tint = accent)
                        }
                        IconButton(onClick = { dialog = EditorDialog.TIMER }) {
                            Icon(Icons.Default.HourglassBottom, contentDescription = "Durée de vie")
                        }
                    }
                    IconButton(onClick = {
                        val dossier = viewModel.protegePar(note)
                        when {
                            !note.isProtected -> dialog = EditorDialog.PROTECT
                            locked -> dialog = EditorDialog.UNLOCK
                            dossier != null -> scope.launch { snackbar.showSnackbar(messageProtegePar(dossier)) }
                            else -> dialog = EditorDialog.UNPROTECT
                        }
                    }) {
                        Icon(
                            if (locked) Icons.Default.Lock else Icons.Default.LockOpen,
                            contentDescription = "Protection"
                        )
                    }
                    Box {
                        IconButton(onClick = { showShareMenu = true }) {
                            Icon(Icons.Default.Share, contentDescription = "Partager")
                        }
                        DropdownMenu(expanded = showShareMenu, onDismissRequest = { showShareMenu = false }) {
                            DropdownMenuItem(
                                text = { Text("Markdown (.md)") },
                                onClick = {
                                    showShareMenu = false
                                    Exporter.shareAsFile(
                                        context,
                                        Exporter.safeFileName(title, "md"),
                                        Exporter.noteToMarkdown(note.copy(title = title), blocks),
                                        "text/markdown"
                                    )
                                }
                            )
                            DropdownMenuItem(
                                text = { Text("Fichier 36Note (.36note)") },
                                onClick = {
                                    showShareMenu = false
                                    scope.launch {
                                        Exporter.partagerSauvegarde(context, Exporter.safeFileName(title, "36note")) {
                                            viewModel.ecrireDocument(it, note)
                                        }?.let { Toast.makeText(context, it, Toast.LENGTH_LONG).show() }
                                    }
                                }
                            )
                            DropdownMenuItem(
                                text = { Text("OneNote / HTML (mise en forme)") },
                                onClick = {
                                    showShareMenu = false
                                    Exporter.shareAsFile(
                                        context,
                                        Exporter.safeFileName(title, "html"),
                                        HtmlSupport.noteToHtml(title, blocks),
                                        "text/html"
                                    )
                                }
                            )
                            DropdownMenuItem(
                                text = { Text("Google Keep (mise en forme)") },
                                onClick = {
                                    showShareMenu = false
                                    Exporter.shareToKeep(
                                        context,
                                        title.ifBlank { "Note" },
                                        Exporter.blocksToKeepText(blocks)
                                    )
                                }
                            )
                            if (CsvSupport.hasTable(blocks)) {
                                DropdownMenuItem(
                                    text = { Text("Tableau en CSV (.csv)") },
                                    onClick = {
                                        showShareMenu = false
                                        Exporter.shareAsFile(
                                            context,
                                            Exporter.safeFileName(title, "csv"),
                                            CsvSupport.blocksToCsv(blocks),
                                            "text/csv"
                                        )
                                    }
                                )
                            }
                            DropdownMenuItem(
                                text = { Text("Texte brut") },
                                onClick = {
                                    showShareMenu = false
                                    Exporter.shareAsText(
                                        context,
                                        title,
                                        Exporter.blocksToMarkdown(blocks)
                                    )
                                }
                            )
                        }
                    }
                    IconButton(onClick = { dialog = EditorDialog.DELETE }) {
                        Icon(Icons.Default.Delete, contentDescription = "Supprimer")
                    }
                }
            )
            if (editing && !locked) {
                val styleCourant = blocks.firstOrNull { it.id == activeBlockId }?.let { block ->
                    val cellKey = activeCellKey
                    val spans = if (block.type == BlockType.TABLE && cellKey != null) {
                        TableData.parseKey(cellKey)?.let { (row, col) -> block.table?.spansAt(row, col) }.orEmpty()
                    } else block.spans
                    TextStyles.spanTouching(spans, activeSelection.min)
                }
                // Menu « Styles » (1.27) : la cellule, le paragraphe ou la liste du curseur.
                val etatStyles = blocks.firstOrNull { it.id == activeBlockId }?.let { block ->
                    val cellKey = activeCellKey
                    when {
                        block.type == BlockType.TABLE && cellKey != null ->
                            TableData.parseKey(cellKey)?.let { (row, col) ->
                                val table = block.table ?: return@let null
                                if (row !in table.rows.indices || col !in 0 until table.colCount) return@let null
                                MenuStyles.etat(table.rows[row].getOrElse(col) { "" }, table.spansAt(row, col), activeSelection.min, activeSelection.max, null)
                            }
                        block.type == BlockType.TABLE || block.type == BlockType.IMAGE -> null
                        else -> MenuStyles.etat(block.text, block.spans, activeSelection.min, activeSelection.max, block)
                    }
                } ?: MenuStyles.EtatStyles()
                RubanTelephone(
                    style = styleCourant,
                    nuit = pageSombre,
                    mono = monoPage,
                    onAttribut = { styleSelection(colorIndex = null, sizeStep = null, attribut = it) },
                    onCouleur = { styleSelection(colorIndex = it, sizeStep = null) },
                    onTaille = { sens ->
                        val pt = styleCourant?.taillePt
                        if (pt != null) {
                            // Une taille en points posée : A+ / A− avancent dans la liste des points.
                            val i = TAILLES_POINTS.indexOf(pt).let { if (it < 0) 4 else it }
                            styleSelection(colorIndex = null, sizeStep = null, taillePt = TAILLES_POINTS[(i + sens).coerceIn(0, TAILLES_POINTS.lastIndex)])
                        } else {
                            val cran = ((styleCourant?.sizeStep ?: 0) + sens).coerceIn(-2, 3)
                            styleSelection(colorIndex = null, sizeStep = cran)
                        }
                    },
                    onTaillePt = { pt -> styleSelection(colorIndex = null, sizeStep = null, taillePt = pt) },
                    onSurligneur = { index ->
                        if (index == null) styleSelection(colorIndex = null, sizeStep = null, retirerSurligneur = true)
                        else styleSelection(colorIndex = null, sizeStep = null, surligneur = index)
                    },
                    alignement = blocks.firstOrNull { it.id == activeBlockId }?.let { Alignement.depuis(it.alignement) },
                    typeBloc = blocActif()?.type,
                    onAligner = { valeur ->
                        val image = blocks.firstOrNull { it.id == activeBlockId && it.type == BlockType.IMAGE }
                        if (image != null) {
                            // Une image touchée juste avant : c'est elle qu'on aligne.
                            commit(blocks.map { if (it.id == image.id) it.copy(alignement = valeur?.name) else it })
                        } else if (blocActif() == null) {
                            scope.launch { snackbar.showSnackbar("Placez le curseur dans le paragraphe à aligner.") }
                        } else {
                            val avant = blocks
                            val apres = PageWord.aligner(blocks, activeBlockId, activeSelection.min, activeSelection.max, valeur)
                            commit(apres)
                            focusDemande = PageWord.suivreCurseur(avant, apres, activeBlockId!!, activeSelection.min)
                        }
                    },
                    onEffacer = { styleSelection(colorIndex = null, sizeStep = null, reset = true) },
                    onListe = { type ->
                        if (blocActif() == null) {
                            scope.launch { snackbar.showSnackbar("Placez le curseur sur les lignes à convertir.") }
                        } else {
                            val avant = blocks
                            val apres = PageWord.basculerListe(blocks, activeBlockId, activeSelection.min, activeSelection.max, type)
                            commit(apres)
                            focusDemande = PageWord.suivreCurseur(avant, apres, activeBlockId!!, activeSelection.min)
                        }
                    },
                    onTrier = {
                        val actif = blocActif()
                        if (actif == null) {
                            scope.launch { snackbar.showSnackbar("Placez le curseur dans le paragraphe à trier.") }
                        } else {
                            commit(blocks.map { if (it.id == actif.id) PageWord.trier(it) else it })
                        }
                    },
                    onTableau = { dialog = EditorDialog.TABLE },
                    onImage = { choisirImage() },
                    onRechercher = { dialog = EditorDialog.RECHERCHE },
                    onNuit = { viewModel.setWordNuit(!pageSombre) },
                    onMono = { viewModel.setWordMono(!monoPage) },
                    etatStyles = etatStyles,
                    onStyle = { appliquerStyleMenu(it, etatStyles) }
                )
            }
          }
        },
        bottomBar = {
            run {
                if (editing && !locked) {
                    val textes = blocks.filter { it.type != BlockType.TABLE && it.type != BlockType.IMAGE }
                    val caracteres = textes.sumOf { it.text.length }
                    val mots = textes.sumOf { b -> b.text.split(Regex("\\s+")).count { it.isNotBlank() } }
                    BarreEtatWord("$caracteres caractère(s)   ·   $mots mot(s)")
                }
            }
        },
        // Le clavier ne doit plus recouvrir la ligne en cours de saisie
        modifier = Modifier.imePadding()
    ) { padding ->
        if (locked) {
            LockedPlaceholder(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding),
                onUnlock = { dialog = EditorDialog.UNLOCK }
            )
            return@Scaffold
        }

        ZonePage(forcer = nuitPage != null, sombre = nuitPage == true, protegee = note.isProtected) {
        val couleurs = couleursPage(accent)
        val numeros = PageWord.premiersNumeros(blocks)
        LazyColumn(
            contentPadding = PaddingValues(8.dp, 4.dp, 8.dp, 96.dp),
            verticalArrangement = Arrangement.spacedBy(0.dp),
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
        ) {
            item {
                if (editing) {
                    TextField(
                        value = title,
                        onValueChange = { tape ->
                            val borne = titreBorne(tape)
                            title = borne
                            connu = connu.copy(title = borne)
                            // la mise en forme ne vise jamais le titre
                            activeBlockId = null
                            activeCellKey = null
                            viewModel.rename(noteId, borne)
                            history.record(EditorSnapshot(borne, blocks), System.currentTimeMillis(), TITLE_FIELD)
                        },
                        placeholder = { Text("Titre de la note") },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.headlineSmall,
                        colors = TextFieldDefaults.colors(
                            focusedContainerColor = Color.Transparent,
                            unfocusedContainerColor = Color.Transparent
                        ),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                        modifier = Modifier.fillMaxWidth()
                    )
                } else {
                    Text(
                        title.ifBlank { "Note sans titre" },
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { editing = true }
                    )
                }
                note.expiresAt?.let { expiry ->
                    Text(
                        "Note temporaire — expire dans ${Expiry.remainingLabel(expiry)}",
                        style = MaterialTheme.typography.labelMedium,
                        color = accent,
                        modifier = Modifier.padding(top = 4.dp)
                    )
                }
                Spacer(Modifier.height(8.dp))
                HorizontalDivider(color = accent.copy(alpha = 0.4f))
            }

            run {
                items(blocks.size, key = { blocks[it].id }) { index ->
                    val block = blocks[index]
                    BlocPage(
                        block = block,
                        numeroListe = numeros[index],
                        focusOffset = focusDemande?.takeIf { it.first == block.id }?.second,
                        onFocusServi = { focusDemande = null },
                        onCollerTableau = { position, grille ->
                            val tableau = Block(type = BlockType.TABLE, table = com.note36.app.data.CopieTableau.nouveauTableau(grille))
                            commit(PageWord.insererSousLeCurseur(blocks, block.id, position, tableau))
                        },
                        onEntree = { position ->
                            val resultat = PageWord.entreeDansStyle(blocks, block.id, position)
                            if (resultat != null) {
                                commit(resultat.first, block.id)
                                focusDemande = resultat.second
                            }
                            resultat != null
                        },
                        onEffacerDebut = {
                            val (fusion, curseur) = PageWord.fusionnerAvecPrecedent(blocks, block.id)
                            if (fusion != blocks) {
                                commit(fusion)
                                focusDemande = curseur
                            }
                        },
                        editing = editing,
                        mono = monoPage,
                        couleurs = couleurs,
                        onChange = { updated -> commit(blocks.map { if (it.id == block.id) updated else it }, block.id) },
                        onDelete = {
                            // Le fichier de l'image reste jusqu'à la fermeture de la note (1.27) :
                            // l'annulation peut la rendre (`NotesViewModel.menageImages`).
                            commit(blocks.filterNot { it.id == block.id })
                        },
                        onMove = { direction ->
                            val target = index + direction
                            if (target in blocks.indices) {
                                val mutable = blocks.toMutableList()
                                mutable.add(target, mutable.removeAt(index))
                                commit(mutable)
                            }
                        },
                        onRequestEdit = { editing = true },
                        onSelectionChange = { blockId, cellKey, selection ->
                            activeBlockId = blockId
                            activeCellKey = cellKey
                            activeSelection = selection
                        }
                    )
                }
                // Après un tableau ou une image en fin de note, une ligne où continuer d'écrire.
                val dernier = blocks.lastOrNull()
                if (dernier == null || dernier.type == BlockType.TABLE || dernier.type == BlockType.IMAGE) {
                    item(key = "ligne-a-ecrire") {
                        LigneAEcrire(couleurs) {
                            editing = true
                            commit(blocks + Block(type = BlockType.TEXT))
                        }
                    }
                }
            }

            if (!editing && detectedLinks.isNotEmpty()) {
                item {
                    Column(Modifier.padding(top = 12.dp)) {
                        HorizontalDivider()
                        Text(
                            "Liens détectés",
                            style = MaterialTheme.typography.labelLarge,
                            modifier = Modifier.padding(vertical = 8.dp)
                        )
                        detectedLinks.forEach { link ->
                            AssistChip(
                                onClick = { openLink(context, link) },
                                label = { Text(link, maxLines = 1) },
                                leadingIcon = {
                                    Icon(Icons.Default.Link, contentDescription = null, Modifier.size(16.dp))
                                },
                                colors = AssistChipDefaults.assistChipColors(
                                    labelColor = MaterialTheme.colorScheme.primary
                                ),
                                modifier = Modifier.padding(bottom = 6.dp)
                            )
                        }
                    }
                }
            }

        }
        }
    }

    when (dialog) {
        null -> Unit

        EditorDialog.RECHERCHE -> RechercheWord(
            blocs = blocks,
            onRemplacer = { nouveaux, n ->
                commit(nouveaux)
                dialog = null
                scope.launch { snackbar.showSnackbar("$n remplacement(s)") }
            },
            onFermer = { dialog = null }
        )

        EditorDialog.COLOR -> ColorPickerDialog(
            current = note.colorIndex,
            onDismiss = { dialog = null },
            onPick = { viewModel.setColor(noteId, it) }
        )

        EditorDialog.TIMER -> ExpiryDialog(
            currentExpiry = note.expiresAt,
            onDismiss = { dialog = null },
            onConfirm = {
                viewModel.setExpiry(noteId, it)
                dialog = null
            }
        )

        EditorDialog.DELETE -> ConfirmDialog(
            title = "Supprimer la note",
            message = "Cette note sera supprimée définitivement.",
            confirmLabel = "Supprimer",
            onDismiss = { dialog = null },
            onConfirm = {
                dialog = null
                viewModel.delete(noteId)
                viewModel.closeNote()
            }
        )

        EditorDialog.PROTECT -> CreatePasswordDialog(
            targetName = title,
            biometricAvailable = Biometrics.isAvailable(context),
            onDismiss = { dialog = null },
            onConfirm = { password, useBiometric, autoRelock ->
                val ok = viewModel.setLock(noteId, password, autoRelock)
                dialog = null
                if (ok && useBiometric) {
                    LockFlow.enableBiometric(activity, viewModel, noteId, title) { success, message ->
                        scope.launch {
                            snackbar.showSnackbar(
                                if (success) "Protection activée avec biométrie" else message ?: "Protection activée"
                            )
                        }
                    }
                } else {
                    scope.launch { snackbar.showSnackbar(if (ok) "Note protégée" else "Note déjà protégée") }
                }
            }
        )

        EditorDialog.UNPROTECT -> ConfirmDialog(
            title = "Retirer la protection",
            message = messageSansProtection(viewModel.protectionAuDessus(note.lockOwnerId ?: noteId)),
            confirmLabel = "Retirer",
            onDismiss = { dialog = null },
            onConfirm = {
                val ownerId = note.lockOwnerId ?: noteId
                val ok = viewModel.removeLock(ownerId)
                dialog = null
                scope.launch { snackbar.showSnackbar(if (ok) "Protection retirée" else viewModel.raisonDuRefus(ownerId)) }
            }
        )

        EditorDialog.UNLOCK -> {
            val ownerId = note.lockOwnerId ?: noteId
            val owner = all.firstOrNull { it.id == ownerId }
            if (owner == null) dialog = null else UnlockDialog(
                targetName = owner.title,
                biometricEnabled = owner.lock?.biometric != null && Biometrics.isAvailable(context),
                errorMessage = unlockError,
                onDismiss = { dialog = null; unlockError = null },
                onBiometric = {
                    LockFlow.unlockWithBiometric(activity, viewModel, ownerId, owner.title) { ok, message ->
                        if (ok) {
                            dialog = null
                            unlockError = null
                        } else unlockError = message
                    }
                },
                onSubmit = { password ->
                    val ouvert = viewModel.unlock(ownerId, password)
                    if (ouvert == true) dialog = null
                    unlockError = if (ouvert == false) "Mot de passe incorrect" else null
                }
            )
        }

        EditorDialog.TABLE -> TableSizeDialog(
            onDismiss = { dialog = null },
            onConfirm = { rows, columns, header ->
                val tableau = Block(type = BlockType.TABLE, table = TableData.of(rows, columns, header))
                commit(PageWord.insererSousLeCurseur(blocks, activeBlockId, activeSelection.max, tableau))
                dialog = null
                editing = true
            }
        )
    }

    if (imageEnCours) {
        // Réduire une photo prend une seconde : sans ce mot, l'utilisateur croit que son choix
        // n'a rien donné et recommence.
        AlertDialog(
            onDismissRequest = { },
            title = { Text("Image") },
            text = { Text("Préparation de l'image…") },
            confirmButton = { }
        )
    }

    imageErreur?.let { texte ->
        ConfirmDialog(
            title = "Image",
            message = texte,
            confirmLabel = "D'accord",
            seulBouton = true,
            onDismiss = { imageErreur = null },
            onConfirm = { imageErreur = null }
        )
    }
}

/** Barre de mise en forme du texte sélectionné : couleur, taille, remise à zéro. */

/** La page, dans son propre mode clair ou sombre quand il est forcé. */
@Composable
private fun ZonePage(forcer: Boolean, sombre: Boolean, protegee: Boolean, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalNoteProtegee provides protegee) {
        if (forcer) Note36Zone(sombre = sombre, content = content) else content()
    }
}
