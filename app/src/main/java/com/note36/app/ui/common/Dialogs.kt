package com.note36.app.ui.common

import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Fingerprint
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import com.note36.app.data.Item
import com.note36.app.ui.theme.Palette
import com.note36.app.util.Expiry
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * Longueur minimale du mot de passe protégeant une note.
 *
 * C'est de lui seul que dépend la clé AES-256 : quatre caractères se retrouvent en quelques
 * secondes hors de l'appareil, où le nombre d'essais n'est pas limité.
 */
private const val MIN_PASSWORD_LENGTH = 8

/** Boîte de dialogue générique de saisie de texte (créer / renommer). */
@Composable
fun TextPromptDialog(
    title: String,
    label: String,
    initial: String = "",
    confirmLabel: String = "Valider",
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit
) {
    var value by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            OutlinedTextField(
                value = value,
                onValueChange = { value = it },
                label = { Text(label) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                modifier = Modifier.fillMaxWidth()
            )
        },
        confirmButton = { TextButton(onClick = { onConfirm(value.trim()) }) { Text(confirmLabel) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler") } }
    )
}

/** Choix de la couleur d'un dossier ou d'une note. */
@Composable
fun ColorPickerDialog(
    current: Int,
    onDismiss: () -> Unit,
    onPick: (Int) -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Couleur") },
        text = {
            LazyVerticalGrid(
                columns = GridCells.Fixed(5),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.height(190.dp)
            ) {
                items(Palette.accents.size) { index ->
                    val color = Palette.accent(index)
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(44.dp)
                            .background(color, CircleShape)
                            .border(
                                width = if (index == current) 3.dp else 0.dp,
                                color = MaterialTheme.colorScheme.onSurface,
                                shape = CircleShape
                            )
                            .selectable(index == current, role = Role.RadioButton) { onPick(index) }
                            .semantics { contentDescription = Palette.noms[index] }
                    ) {
                        if (index == current) {
                            Icon(Icons.Default.Check, contentDescription = null, tint = Color.White)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Fermer") } }
    )
}

/** Choix de la durée de vie d'une note ou d'un dossier temporaire. */
@Composable
fun ExpiryDialog(
    currentExpiry: Long?,
    onDismiss: () -> Unit,
    onConfirm: (Long?) -> Unit
) {
    var amount by remember { mutableStateOf("1") }
    var span by remember { mutableStateOf(Expiry.Span.DAYS) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Note temporaire") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (currentExpiry != null) {
                    Text(
                        "Expire dans ${Expiry.remainingLabel(currentExpiry)}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.primary
                    )
                }
                Text(
                    "L'élément sera supprimé automatiquement une fois le délai écoulé.",
                    style = MaterialTheme.typography.bodySmall
                )
                OutlinedTextField(
                    value = amount,
                    onValueChange = { input -> amount = input.filter { it.isDigit() }.take(4) },
                    label = { Text("Durée") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier = Modifier.fillMaxWidth()
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Expiry.Span.entries.forEach { candidate ->
                        FilterChip(
                            selected = span == candidate,
                            onClick = { span = candidate },
                            label = { Text(candidate.label.replaceFirstChar { it.uppercase() }) }
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val value = amount.toIntOrNull()?.coerceAtLeast(1) ?: 1
                onConfirm(Expiry.computeExpiry(value, span))
            }) { Text("Programmer") }
        },
        dismissButton = {
            Row {
                TextButton(onClick = { onConfirm(null) }) { Text("Permanent") }
                TextButton(onClick = onDismiss) { Text("Annuler") }
            }
        }
    )
}

/** Choix du moment où un élément protégé se referme. */
@Composable
private fun LockModeOptions(
    autoRelock: Boolean,
    onChange: (Boolean) -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Reverrouillage", style = MaterialTheme.typography.labelLarge)
        LockModeOption(
            title = "À la fermeture de l'application",
            detail = "Reste ouvert pendant l'utilisation ; se referme aussi via le bouton des réglages.",
            selected = !autoRelock,
            onClick = { onChange(false) }
        )
        LockModeOption(
            title = "Dès que je quitte l'élément",
            detail = "Se referme immédiatement en sortant de la note ou du dossier.",
            selected = autoRelock,
            onClick = { onChange(true) }
        )
    }
}

@Composable
private fun LockModeOption(
    title: String,
    detail: String,
    selected: Boolean,
    onClick: () -> Unit
) {
    Row(
        verticalAlignment = Alignment.Top,
        modifier = Modifier
            .fillMaxWidth()
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .padding(vertical = 4.dp)
    ) {
        RadioButton(selected = selected, onClick = null, modifier = Modifier.minimumInteractiveComponentSize())
        Column(Modifier.padding(start = 4.dp)) {
            Text(title, style = MaterialTheme.typography.bodyMedium)
            Text(
                detail,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
    }
}

/** Modification du mode de reverrouillage d'un élément déjà protégé. */
@Composable
fun LockModeDialog(
    targetName: String,
    autoRelock: Boolean,
    onDismiss: () -> Unit,
    onConfirm: (Boolean) -> Unit
) {
    var value by remember { mutableStateOf(autoRelock) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Verrouillage de « $targetName »") },
        text = { LockModeOptions(autoRelock = value, onChange = { value = it }) },
        confirmButton = { TextButton(onClick = { onConfirm(value) }) { Text("Enregistrer") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler") } }
    )
}

/** Calcul lancé par le bouton d'une fenêtre, un seul à la fois ; la fenêtre fermée l'abandonne. */
private class Calcul(private val scope: CoroutineScope) {
    var enCours by mutableStateOf(false)
        private set

    fun lancer(action: suspend () -> Unit) {
        if (enCours) return
        enCours = true
        scope.launch { try { action() } finally { enCours = false } }
    }
}

@Composable
private fun rememberCalcul(): Calcul {
    val scope = rememberCoroutineScope()
    return remember { Calcul(scope) }
}

/** Création d'un mot de passe pour protéger une note ou un dossier. */
@Composable
fun CreatePasswordDialog(
    targetName: String,
    biometricAvailable: Boolean,
    onDismiss: () -> Unit,
    onConfirm: suspend (password: String, useBiometric: Boolean, autoRelock: Boolean) -> Unit
) {
    val calcul = rememberCalcul()
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    var useBiometric by remember { mutableStateOf(biometricAvailable) }
    var autoRelock by remember { mutableStateOf(false) }
    val error = when {
        password.isNotEmpty() && password.length < MIN_PASSWORD_LENGTH ->
            "Au moins $MIN_PASSWORD_LENGTH caractères"

        confirmation.isNotEmpty() && confirmation != password -> "Les mots de passe diffèrent"
        else -> null
    }

    AlertDialog(
        onDismissRequest = { if (!calcul.enCours) onDismiss() },
        // Sur un petit écran, le clavier cachait les boutons sans qu'on puisse descendre jusqu'à eux.
        properties = DialogProperties(decorFitsSystemWindows = false),
        modifier = Modifier.imePadding(),
        title = { Text("Protéger « $targetName »") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    "Le contenu sera chiffré (AES-256). Le mot de passe n'est stocké nulle part : " +
                        "s'il est perdu, le contenu est irrécupérable.",
                    style = MaterialTheme.typography.bodySmall
                )
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text("Mot de passe") },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = confirmation,
                    onValueChange = { confirmation = it },
                    label = { Text("Confirmation") },
                    singleLine = true,
                    isError = error != null,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                    modifier = Modifier.fillMaxWidth()
                )
                if (error != null) {
                    Text(error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                }
                if (biometricAvailable) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .toggleable(value = useBiometric, role = Role.Switch, onValueChange = { useBiometric = it })
                            .padding(vertical = 4.dp)
                    ) {
                        Icon(Icons.Default.Fingerprint, contentDescription = null)
                        Text(
                            "Déverrouillage biométrique",
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier
                                .weight(1f)
                                .padding(start = 8.dp)
                        )
                        Switch(checked = useBiometric, onCheckedChange = null, modifier = Modifier.minimumInteractiveComponentSize())
                    }
                }
                LockModeOptions(autoRelock = autoRelock, onChange = { autoRelock = it })
            }
        },
        confirmButton = {
            TextButton(
                enabled = !calcul.enCours && password.length >= MIN_PASSWORD_LENGTH && password == confirmation,
                onClick = { calcul.lancer { onConfirm(password, useBiometric, autoRelock) } }
            ) { Text(if (calcul.enCours) "Chiffrement…" else "Protéger") }
        },
        dismissButton = { TextButton(enabled = !calcul.enCours, onClick = onDismiss) { Text("Annuler") } }
    )
}

/** Saisie du mot de passe pour ouvrir un élément protégé. */
@Composable
fun UnlockDialog(
    targetName: String,
    biometricEnabled: Boolean,
    errorMessage: String?,
    onDismiss: () -> Unit,
    onBiometric: () -> Unit,
    onSubmit: suspend (String) -> Unit
) {
    var password by remember { mutableStateOf("") }
    val calcul = rememberCalcul()

    AlertDialog(
        onDismissRequest = { if (!calcul.enCours) onDismiss() },
        title = { Text("Déverrouiller « $targetName »") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text("Mot de passe") },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Password,
                        imeAction = ImeAction.Done
                    ),
                    modifier = Modifier.fillMaxWidth()
                )
                if (errorMessage != null) {
                    Text(errorMessage, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                }
                if (biometricEnabled) {
                    Button(enabled = !calcul.enCours, onClick = onBiometric, modifier = Modifier.fillMaxWidth()) {
                        Icon(Icons.Default.Fingerprint, contentDescription = null)
                        Text("  Utiliser la biométrie")
                    }
                }
            }
        },
        confirmButton = {
            TextButton(enabled = !calcul.enCours, onClick = { calcul.lancer { onSubmit(password) } }) {
                Text(if (calcul.enCours) "Ouverture…" else "Ouvrir")
            }
        },
        dismissButton = { TextButton(enabled = !calcul.enCours, onClick = onDismiss) { Text("Annuler") } }
    )
}

/** Sélection du dossier de destination pour déplacer une note ou un dossier. */
@Composable
fun FolderPickerDialog(
    itemName: String,
    folders: List<Pair<Item, Int>>,
    currentParentId: String?,
    onDismiss: () -> Unit,
    onPick: (String?) -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Déplacer « $itemName »") },
        text = {
            LazyColumn(modifier = Modifier.heightIn(max = 380.dp)) {
                item {
                    DestinationRow(
                        label = "Accueil",
                        depth = 0,
                        icon = Icons.Default.Home,
                        selected = currentParentId == null,
                        onClick = { onPick(null) }
                    )
                }
                items(folders.size) { index ->
                    val (folder, depth) = folders[index]
                    DestinationRow(
                        label = folder.title.ifBlank { "Sans titre" },
                        depth = depth + 1,
                        icon = if (folder.lockOwnerId != null) Icons.Default.Lock else Icons.Default.Folder,
                        selected = folder.id == currentParentId,
                        onClick = { onPick(folder.id) }
                    )
                }
                if (folders.isEmpty()) {
                    item {
                        Text(
                            "Aucun dossier disponible : créez-en un d'abord.",
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(vertical = 12.dp)
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Fermer") } }
    )
}

@Composable
private fun DestinationRow(
    label: String,
    depth: Int,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    selected: Boolean,
    onClick: () -> Unit
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(enabled = !selected, onClick = onClick)
            .padding(start = (depth * 16).dp, top = 10.dp, bottom = 10.dp, end = 8.dp)
    ) {
        Icon(
            icon,
            contentDescription = null,
            tint = if (selected) MaterialTheme.colorScheme.onSurfaceVariant
            else MaterialTheme.colorScheme.primary
        )
        Text(
            "  $label",
            style = MaterialTheme.typography.bodyLarge,
            color = if (selected) MaterialTheme.colorScheme.onSurfaceVariant
            else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f)
        )
        if (selected) {
            Text(
                "ici",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
    }
}

/** Confirmation générique (suppression, retrait de protection…). */
@Composable
fun ConfirmDialog(
    title: String,
    message: String,
    confirmLabel: String = "Confirmer",
    /** Simple information : rien à annuler. */
    seulBouton: Boolean = false,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(message) },
        confirmButton = {
            TextButton(onClick = onConfirm) {
                Text(confirmLabel, color = if (seulBouton) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = if (seulBouton) null else {
            { TextButton(onClick = onDismiss) { Text("Annuler") } }
        }
    )
}
