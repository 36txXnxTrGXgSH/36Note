package com.note36.app.ui.browser

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.NoteAdd
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.CreateNewFolder
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.FileDownload
import androidx.compose.material.icons.filled.HourglassBottom
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.Settings
import com.note36.app.data.SortMode
import com.note36.app.data.exchange.Exporter
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.IMPORT_REFUSE
import com.note36.app.ui.PENDING_IMPORT
import com.note36.app.ui.common.ColorPickerDialog
import com.note36.app.ui.common.ConfirmDialog
import com.note36.app.ui.common.ServeurBouton
import com.note36.app.ui.common.CreatePasswordDialog
import com.note36.app.ui.common.ExpiryDialog
import com.note36.app.ui.common.FolderPickerDialog
import com.note36.app.ui.common.LockFlow
import com.note36.app.ui.common.LockModeDialog
import com.note36.app.ui.common.TextPromptDialog
import com.note36.app.ui.common.UnlockDialog
import com.note36.app.ui.theme.isDarkTheme
import com.note36.app.util.AppForeground
import com.note36.app.util.Biometrics
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private sealed interface BrowserDialog {
    data class Create(val type: ItemType, val temporary: Boolean) : BrowserDialog
    data class Rename(val id: String) : BrowserDialog
    data class Colorize(val id: String) : BrowserDialog
    data class Timer(val id: String) : BrowserDialog
    data class Protect(val id: String) : BrowserDialog
    /** [id] : élément détenant le mot de passe. [targetId] : élément à ouvrir ensuite (ou null). */
    data class Unlock(val id: String, val targetId: String?) : BrowserDialog
    data class RemoveProtection(val id: String) : BrowserDialog
    data class Delete(val id: String) : BrowserDialog
    data class Move(val id: String) : BrowserDialog
    data class LockMode(val id: String) : BrowserDialog
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BrowserScreen(viewModel: NotesViewModel, activity: FragmentActivity?) {
    val all by viewModel.items.collectAsState()
    val gridView by viewModel.gridView.collectAsState()
    val sortMode by viewModel.sortMode.collectAsState()
    val blinkTemporary by viewModel.blinkTemporary.collectAsState()
    val dark = isDarkTheme()
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }

    var dialog by remember { mutableStateOf<BrowserDialog?>(null) }
    var sheetItemId by remember { mutableStateOf<String?>(null) }
    var showCreateSheet by remember { mutableStateOf(false) }
    var searching by remember { mutableStateOf(false) }
    var reordering by remember { mutableStateOf(false) }
    var unlockError by remember { mutableStateOf<String?>(null) }

    val currentFolder = all.firstOrNull { it.id == viewModel.currentFolderId }
    val query = viewModel.query

    // Nombre de notes contenues dans chaque dossier, calculé en un seul passage.
    val folderCounts = remember(all) { viewModel.folderCounts(all) }

    val visible = remember(all, viewModel.currentFolderId, query, viewModel.unlockedIds, sortMode) {
        val candidates = if (query.isBlank()) {
            all.filter { it.parentId == viewModel.currentFolderId }
        } else {
            all.filter { item ->
                item.title.contains(query, ignoreCase = true) ||
                    (!viewModel.isLocked(item) && viewModel.preview(item).contains(query, ignoreCase = true))
            }
        }
        viewModel.sorted(candidates, sortMode)
    }

    // Les aperçus déchiffrent et parcourent le contenu : on les calcule une fois par liste
    // plutôt qu'à chaque recomposition de chaque carte.
    val previews = remember(visible, viewModel.unlockedIds) {
        visible.filter { it.isNote }.associate { it.id to viewModel.preview(it) }
    }

    // Dossier visé au moment où le sélecteur est ouvert (l'écran peut changer entre-temps).
    var importTargetId by remember { mutableStateOf<String?>(null) }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val destination = importTargetId
        importTargetId = null
        if (uri != null) {
            scope.launch {
                val bytes = withContext(Dispatchers.IO) { Exporter.readBytes(context, uri) }
                val count = if (bytes != null) {
                    viewModel.importBytes(bytes, targetFolderId = destination)
                } else {
                    0
                }
                // PENDING_IMPORT : l'application demande d'abord quelle version conserver
                // IMPORT_REFUSE : la raison s'affiche déjà dans la boîte de dialogue de l'import
                if (count != PENDING_IMPORT && count != IMPORT_REFUSE) {
                    snackbar.showSnackbar(
                        if (count > 0) "$count élément(s) importé(s)"
                        else "Import impossible : fichier illisible ou dossier verrouillé"
                    )
                }
            }
        }
    }

    Scaffold(
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            TopAppBar(
                title = {
                    if (searching) {
                        OutlinedTextField(
                            value = query,
                            onValueChange = { viewModel.query = it },
                            placeholder = { Text("Rechercher…") },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                            modifier = Modifier.fillMaxWidth()
                        )
                    } else {
                        Text(
                            currentFolder?.title ?: "36Note",
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                },
                navigationIcon = {
                    if (currentFolder != null && !searching) {
                        IconButton(onClick = { viewModel.openFolder(currentFolder.parentId) }) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Retour")
                        }
                    }
                },
                actions = {
                    IconButton(onClick = {
                        reordering = !reordering
                        if (reordering) {
                            searching = false
                            viewModel.query = ""
                            // Le résultat du glisser-déposer n'est visible qu'en classement manuel
                            viewModel.setSortMode(SortMode.MANUAL)
                        }
                    }) {
                        Icon(
                            if (reordering) Icons.Default.Done else Icons.Default.SwapVert,
                            contentDescription = if (reordering) "Terminer" else "Réorganiser au doigt",
                            tint = if (reordering) MaterialTheme.colorScheme.primary
                            else MaterialTheme.colorScheme.onSurface
                        )
                    }
                    IconButton(onClick = {
                        searching = !searching
                        if (!searching) viewModel.query = ""
                    }) {
                        Icon(
                            if (searching) Icons.Default.Close else Icons.Default.Search,
                            contentDescription = "Rechercher"
                        )
                    }
                    IconButton(onClick = {
                        importTargetId = viewModel.currentFolderId
                        importLauncher.launch(arrayOf("*/*"))
                        // Après le lancement seulement : un échec ne doit pas laisser
                        // le drapeau armé et faire sauter le reverrouillage suivant.
                        AppForeground.expectExternalActivity()
                    }) {
                        Icon(Icons.Default.FileDownload, contentDescription = "Importer un fichier")
                    }
                    // Accès rapide au pont web : l'allumer ou le couper sans passer par les
                    // réglages, et voir d'un coup d'œil s'il tourne.
                    ServeurBouton()
                    IconButton(onClick = { viewModel.showSettings = true }) {
                        Icon(Icons.Default.Settings, contentDescription = "Réglages")
                    }
                }
            )
        },
        floatingActionButton = {
            ExtendedFloatingActionButton(
                onClick = { showCreateSheet = true },
                icon = { Icon(Icons.Default.Add, contentDescription = null) },
                text = { Text("Créer") }
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
        ) {
            Breadcrumb(viewModel, all)

            if (visible.isEmpty()) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(
                        if (query.isBlank()) "Rien ici pour l'instant.\nAppuyez sur « Créer »."
                        else "Aucun résultat",
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            } else if (reordering) {
                Text(
                    "Maintenez une ligne appuyée, puis faites-la glisser. " +
                        "Les dossiers et les notes restent dans leur groupe.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp)
                )
                ReorderList(
                    items = visible,
                    dark = dark,
                    onOrderChanged = { viewModel.applyManualOrder(it) }
                )
            } else {
                LazyVerticalGrid(
                    columns = if (gridView) GridCells.Adaptive(168.dp) else GridCells.Fixed(1),
                    contentPadding = PaddingValues(12.dp, 4.dp, 12.dp, 96.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.fillMaxSize()
                ) {
                    items(visible, key = { it.id }) { item ->
                        ItemCard(
                            item = item,
                            viewModel = viewModel,
                            dark = dark,
                            compact = !gridView,
                            count = folderCounts[item.id],
                            preview = previews[item.id].orEmpty(),
                            blink = blinkTemporary && item.expiresAt != null,
                            onOpen = {
                                if (viewModel.isLocked(item)) {
                                    unlockError = null
                                    dialog = BrowserDialog.Unlock(
                                        id = item.lockOwnerId ?: item.id,
                                        targetId = item.id
                                    )
                                } else if (item.isFolder) {
                                    viewModel.openFolder(item.id)
                                    searching = false
                                } else {
                                    viewModel.openNote(item.id)
                                }
                            },
                            onMenu = { sheetItemId = item.id }
                        )
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------- feuille de création
    if (showCreateSheet) {
        ModalBottomSheet(
            onDismissRequest = { showCreateSheet = false },
            sheetState = rememberModalBottomSheetState()
        ) {
            Text(
                "Créer dans ${currentFolder?.title ?: "l'espace principal"}",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp)
            )
            ListItem(
                headlineContent = { Text("Nouveau dossier") },
                leadingContent = { Icon(Icons.Default.CreateNewFolder, contentDescription = null) },
                modifier = Modifier.clickable {
                    showCreateSheet = false
                    dialog = BrowserDialog.Create(ItemType.FOLDER, false)
                }
            )
            ListItem(
                headlineContent = { Text("Nouvelle note") },
                leadingContent = { Icon(Icons.AutoMirrored.Filled.NoteAdd, contentDescription = null) },
                modifier = Modifier.clickable {
                    showCreateSheet = false
                    dialog = BrowserDialog.Create(ItemType.NOTE, false)
                }
            )
            ListItem(
                headlineContent = { Text("Note temporaire") },
                supportingContent = { Text("Supprimée automatiquement après un délai") },
                leadingContent = { Icon(Icons.Default.HourglassBottom, contentDescription = null) },
                modifier = Modifier.clickable {
                    showCreateSheet = false
                    dialog = BrowserDialog.Create(ItemType.NOTE, true)
                }
            )
            ListItem(
                headlineContent = { Text("Dossier temporaire") },
                leadingContent = { Icon(Icons.Default.Timer, contentDescription = null) },
                modifier = Modifier.clickable {
                    showCreateSheet = false
                    dialog = BrowserDialog.Create(ItemType.FOLDER, true)
                }
            )
            Spacer(Modifier.height(24.dp))
        }
    }

    // ------------------------------------------------------------- feuille d'actions
    val sheetItem = all.firstOrNull { it.id == sheetItemId }
    if (sheetItem != null) {
        ItemActionsSheet(
            item = sheetItem,
            viewModel = viewModel,
            onDismiss = { sheetItemId = null },
            onAction = { action ->
                sheetItemId = null
                when (action) {
                    ItemAction.RENAME -> dialog = BrowserDialog.Rename(sheetItem.id)
                    ItemAction.MOVE -> dialog = BrowserDialog.Move(sheetItem.id)
                    ItemAction.COLOR -> dialog = BrowserDialog.Colorize(sheetItem.id)
                    ItemAction.PIN -> viewModel.togglePinned(sheetItem.id)
                    ItemAction.TIMER -> dialog = BrowserDialog.Timer(sheetItem.id)
                    ItemAction.PROTECT -> dialog = BrowserDialog.Protect(sheetItem.id)
                    ItemAction.UNPROTECT -> {
                        val ownerId = sheetItem.lockOwnerId ?: sheetItem.id
                        if (viewModel.isLocked(sheetItem)) {
                            unlockError = null
                            dialog = BrowserDialog.Unlock(ownerId, null)
                        } else {
                            dialog = BrowserDialog.RemoveProtection(ownerId)
                        }
                    }

                    ItemAction.BIOMETRIC -> {
                        val ownerId = sheetItem.lockOwnerId ?: sheetItem.id
                        LockFlow.enableBiometric(activity, viewModel, ownerId, sheetItem.title) { ok, message ->
                            scope.launch {
                                snackbar.showSnackbar(
                                    if (ok) "Déverrouillage biométrique activé" else message ?: "Échec"
                                )
                            }
                        }
                    }

                    ItemAction.SHARE_MARKDOWN -> {
                        if (viewModel.isLocked(sheetItem)) {
                            scope.launch { snackbar.showSnackbar("Déverrouillez l'élément avant de le partager") }
                        } else {
                            Exporter.shareAsFile(
                                context,
                                Exporter.safeFileName(sheetItem.title, "md"),
                                viewModel.exportedMarkdown(sheetItem),
                                "text/markdown"
                            )
                        }
                    }

                    ItemAction.LOCK_MODE -> dialog = BrowserDialog.LockMode(
                        sheetItem.lockOwnerId ?: sheetItem.id
                    )

                    ItemAction.SHARE_ONENOTE -> {
                        if (viewModel.isLocked(sheetItem)) {
                            scope.launch { snackbar.showSnackbar("Déverrouillez l'élément avant de le partager") }
                        } else {
                            Exporter.shareAsFile(
                                context,
                                Exporter.safeFileName(sheetItem.title, "html"),
                                viewModel.exportedHtml(sheetItem),
                                "text/html"
                            )
                        }
                    }

                    ItemAction.SHARE_KEEP -> {
                        if (viewModel.isLocked(sheetItem)) {
                            scope.launch { snackbar.showSnackbar("Déverrouillez l'élément avant de le partager") }
                        } else {
                            Exporter.shareToKeep(
                                context,
                                sheetItem.title.ifBlank { "Note" },
                                viewModel.exportedKeepText(sheetItem)
                            )
                        }
                    }

                    ItemAction.SHARE_DOCUMENT -> Exporter.shareAsFile(
                        context,
                        Exporter.safeFileName(sheetItem.title, "36note"),
                        viewModel.exportedDocument(sheetItem),
                        "application/json"
                    )

                    ItemAction.SHARE_TEXT -> {
                        if (viewModel.isLocked(sheetItem)) {
                            scope.launch { snackbar.showSnackbar("Déverrouillez l'élément avant de le partager") }
                        } else {
                            Exporter.shareAsText(context, sheetItem.title, viewModel.exportedMarkdown(sheetItem))
                        }
                    }

                    ItemAction.DELETE -> dialog = BrowserDialog.Delete(sheetItem.id)
                }
            }
        )
    }

    // ------------------------------------------------------------- dialogues
    when (val current = dialog) {
        null -> Unit

        is BrowserDialog.Create -> TextPromptDialog(
            title = if (current.type == ItemType.FOLDER) "Nouveau dossier" else "Nouvelle note",
            label = "Nom",
            confirmLabel = "Créer",
            onDismiss = { dialog = null },
            onConfirm = { name ->
                val id = if (current.type == ItemType.FOLDER) {
                    viewModel.createFolder(viewModel.currentFolderId, name)
                } else {
                    viewModel.createNote(viewModel.currentFolderId, name)
                }
                if (id == null) {
                    dialog = null
                    scope.launch {
                        snackbar.showSnackbar("Déverrouillez ce dossier avant d'y créer un élément")
                    }
                } else {
                    dialog = if (current.temporary) BrowserDialog.Timer(id) else null
                    if (!current.temporary && current.type == ItemType.NOTE) viewModel.openNote(id)
                }
            }
        )

        is BrowserDialog.Rename -> {
            val item = all.firstOrNull { it.id == current.id }
            if (item == null) dialog = null else TextPromptDialog(
                title = "Renommer",
                label = "Nom",
                initial = item.title,
                onDismiss = { dialog = null },
                onConfirm = {
                    viewModel.rename(item.id, it.ifBlank { item.title })
                    dialog = null
                }
            )
        }

        is BrowserDialog.Colorize -> {
            val item = all.firstOrNull { it.id == current.id }
            if (item == null) dialog = null else ColorPickerDialog(
                current = item.colorIndex,
                onDismiss = { dialog = null },
                onPick = { viewModel.setColor(item.id, it) }
            )
        }

        is BrowserDialog.Timer -> {
            val item = all.firstOrNull { it.id == current.id }
            if (item == null) dialog = null else ExpiryDialog(
                currentExpiry = item.expiresAt,
                onDismiss = { dialog = null },
                onConfirm = {
                    viewModel.setExpiry(item.id, it)
                    dialog = null
                }
            )
        }

        is BrowserDialog.Protect -> {
            val item = all.firstOrNull { it.id == current.id }
            if (item == null) dialog = null else CreatePasswordDialog(
                targetName = item.title,
                biometricAvailable = Biometrics.isAvailable(context),
                onDismiss = { dialog = null },
                onConfirm = { password, useBiometric, autoRelock ->
                    val ok = viewModel.setLock(item.id, password, autoRelock)
                    dialog = null
                    if (ok && useBiometric) {
                        LockFlow.enableBiometric(activity, viewModel, item.id, item.title) { success, message ->
                            scope.launch {
                                snackbar.showSnackbar(
                                    if (success) "Protection activée avec biométrie"
                                    else message ?: "Protection activée (biométrie non configurée)"
                                )
                            }
                        }
                    } else {
                        scope.launch {
                            snackbar.showSnackbar(if (ok) "Protection activée" else "Élément déjà protégé")
                        }
                    }
                }
            )
        }

        is BrowserDialog.Unlock -> {
            val owner = all.firstOrNull { it.id == current.id }

            // Après un déverrouillage réussi : on ouvre l'élément demandé,
            // ou on enchaîne sur le retrait de la protection.
            fun afterUnlock() {
                unlockError = null
                val target = current.targetId?.let { id -> all.firstOrNull { it.id == id } }
                dialog = when {
                    target == null -> BrowserDialog.RemoveProtection(current.id)
                    target.isFolder -> {
                        viewModel.openFolder(target.id)
                        searching = false
                        null
                    }

                    else -> {
                        viewModel.openNote(target.id)
                        null
                    }
                }
            }

            if (owner == null) dialog = null else UnlockDialog(
                targetName = owner.title,
                biometricEnabled = owner.lock?.biometric != null && Biometrics.isAvailable(context),
                errorMessage = unlockError,
                onDismiss = { dialog = null; unlockError = null },
                onBiometric = {
                    LockFlow.unlockWithBiometric(activity, viewModel, owner.id, owner.title) { ok, message ->
                        if (ok) afterUnlock() else unlockError = message
                    }
                },
                onSubmit = { password ->
                    if (viewModel.unlock(owner.id, password)) afterUnlock()
                    else unlockError = "Mot de passe incorrect"
                }
            )
        }

        is BrowserDialog.LockMode -> {
            val owner = all.firstOrNull { it.id == current.id }
            if (owner?.lock == null) dialog = null else LockModeDialog(
                targetName = owner.title.ifBlank { "Sans titre" },
                autoRelock = owner.lock.autoRelock,
                onDismiss = { dialog = null },
                onConfirm = { autoRelock ->
                    viewModel.setAutoRelock(owner.id, autoRelock)
                    dialog = null
                    scope.launch {
                        snackbar.showSnackbar(
                            if (autoRelock) "Se reverrouille à la sortie de l'élément"
                            else "Se reverrouille à la fermeture de l'application"
                        )
                    }
                }
            )
        }

        is BrowserDialog.RemoveProtection -> ConfirmDialog(
            title = "Retirer la protection",
            message = "Le contenu sera de nouveau enregistré en clair sur l'appareil.",
            confirmLabel = "Retirer",
            onDismiss = { dialog = null },
            onConfirm = {
                val ok = viewModel.removeLock(current.id)
                dialog = null
                scope.launch {
                    snackbar.showSnackbar(if (ok) "Protection retirée" else "Déverrouillez d'abord l'élément")
                }
            }
        )

        is BrowserDialog.Move -> {
            val item = all.firstOrNull { it.id == current.id }
            if (item == null) dialog = null else FolderPickerDialog(
                itemName = item.title.ifBlank { "Sans titre" },
                folders = remember(all, item.id) { viewModel.folderTree(excludeSubtreeOf = item.id) },
                currentParentId = item.parentId,
                onDismiss = { dialog = null },
                onPick = { destination ->
                    val result = viewModel.moveItem(item.id, destination)
                    dialog = null
                    scope.launch { snackbar.showSnackbar(result.message) }
                }
            )
        }

        is BrowserDialog.Delete -> {
            val item = all.firstOrNull { it.id == current.id }
            if (item == null) dialog = null else ConfirmDialog(
                title = "Supprimer « ${item.title} » ?",
                message = if (item.isFolder)
                    "Le dossier et tout son contenu seront supprimés définitivement."
                else "Cette note sera supprimée définitivement.",
                confirmLabel = "Supprimer",
                onDismiss = { dialog = null },
                onConfirm = {
                    viewModel.delete(item.id)
                    dialog = null
                }
            )
        }
    }
}

// ---------------------------------------------------------------------------- composants

@Composable
private fun Breadcrumb(viewModel: NotesViewModel, all: List<Item>) {
    val path = remember(all, viewModel.currentFolderId) {
        val chain = mutableListOf<Item>()
        var cursorId: String? = viewModel.currentFolderId
        while (cursorId != null) {
            val node = all.firstOrNull { it.id == cursorId } ?: break
            chain.add(0, node)
            cursorId = node.parentId
        }
        chain
    }
    if (path.isEmpty()) return

    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 4.dp)
    ) {
        Text(
            "Accueil",
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.clickable { viewModel.openFolder(null) }
        )
        path.forEach { folder ->
            Icon(
                Icons.Default.ChevronRight,
                contentDescription = null,
                modifier = Modifier.size(16.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                folder.title,
                style = MaterialTheme.typography.labelLarge,
                color = if (folder.id == viewModel.currentFolderId) MaterialTheme.colorScheme.onSurface
                else MaterialTheme.colorScheme.primary,
                modifier = Modifier.clickable { viewModel.openFolder(folder.id) }
            )
        }
    }
}
