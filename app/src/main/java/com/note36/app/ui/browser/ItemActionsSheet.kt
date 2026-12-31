package com.note36.app.ui.browser

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.DriveFileMove
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DriveFileRenameOutline
import androidx.compose.material.icons.filled.Fingerprint
import androidx.compose.material.icons.filled.HourglassBottom
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.note36.app.data.Item
import com.note36.app.data.exchange.Exporter
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.common.messageProtegePar

/** Menu d'actions ouvert par un appui long sur une tuile. */
internal enum class ItemAction {
    RENAME, MOVE, COLOR, PIN, TIMER, PROTECT, UNPROTECT, BIOMETRIC, LOCK_MODE,
    SHARE_MARKDOWN, SHARE_DOCUMENT, SHARE_KEEP, SHARE_ONENOTE, SHARE_TEXT, DELETE
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ItemActionsSheet(
    item: Item,
    viewModel: NotesViewModel,
    onDismiss: () -> Unit,
    onAction: (ItemAction) -> Unit
) {
    val locked = viewModel.isLocked(item)

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState()) {
        Text(
            item.title.ifBlank { "Sans titre" },
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp)
        )
        HorizontalDivider()

        SheetRow("Renommer", Icons.Default.DriveFileRenameOutline) { onAction(ItemAction.RENAME) }
        SheetRow("Déplacer vers un dossier", Icons.AutoMirrored.Filled.DriveFileMove) { onAction(ItemAction.MOVE) }
        SheetRow("Changer la couleur", Icons.Default.Palette) { onAction(ItemAction.COLOR) }
        SheetRow(if (item.pinned) "Ne plus épingler" else "Épingler", Icons.Default.PushPin) {
            onAction(ItemAction.PIN)
        }
        SheetRow(
            if (item.expiresAt != null) "Modifier la durée de vie" else "Rendre temporaire",
            Icons.Default.HourglassBottom
        ) { onAction(ItemAction.TIMER) }

        HorizontalDivider()

        if (!item.isProtected) {
            SheetRow("Protéger par mot de passe", Icons.Default.Lock) { onAction(ItemAction.PROTECT) }
        } else {
            if (!locked) {
                SheetRow("Activer / renouveler la biométrie", Icons.Default.Fingerprint) {
                    onAction(ItemAction.BIOMETRIC)
                }
                SheetRow("Mode de reverrouillage", Icons.Default.Timer) { onAction(ItemAction.LOCK_MODE) }
            }
            val dossier = viewModel.protegePar(item)
            if (dossier != null) {
                ListItem(
                    headlineContent = { Text(messageProtegePar(dossier)) },
                    leadingContent = { Icon(Icons.Default.Lock, contentDescription = null) },
                )
            } else {
                SheetRow(if (locked) "Déverrouiller pour retirer" else "Retirer la protection", Icons.Default.LockOpen) {
                    onAction(ItemAction.UNPROTECT)
                }
            }
        }

        HorizontalDivider()

        SheetRow("Partager en Markdown (.md)", Icons.Default.Share) { onAction(ItemAction.SHARE_MARKDOWN) }
        SheetRow("Partager le fichier .36note", Icons.Default.Share) { onAction(ItemAction.SHARE_DOCUMENT) }
        SheetRow("Envoyer vers Google Keep", Icons.Default.Share) { onAction(ItemAction.SHARE_KEEP) }
        SheetRow("Exporter vers OneNote (.html)", Icons.Default.Share) { onAction(ItemAction.SHARE_ONENOTE) }
        SheetRow("Partager en texte", Icons.Default.Share) { onAction(ItemAction.SHARE_TEXT) }

        HorizontalDivider()

        SheetRow("Supprimer", Icons.Default.Delete, danger = true) { onAction(ItemAction.DELETE) }
        Spacer(Modifier.height(24.dp))
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SheetRow(
    label: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    danger: Boolean = false,
    onClick: () -> Unit
) {
    val tint = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
    ListItem(
        headlineContent = { Text(label, color = tint) },
        leadingContent = { Icon(icon, contentDescription = null, tint = tint) },
        modifier = Modifier
            .fillMaxWidth()
            .background(androidx.compose.ui.graphics.Color.Transparent)
            .clickable(onClick = onClick)
    )
}
