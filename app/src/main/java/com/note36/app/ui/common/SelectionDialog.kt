package com.note36.app.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.note36.app.data.Item

/**
 * Choix des dossiers et des notes à sauvegarder ou à importer.
 * Cocher un dossier emporte automatiquement tout ce qu'il contient.
 */
@Composable
fun SelectionDialog(
    title: String,
    items: List<Item>,
    confirmLabel: String,
    onDismiss: () -> Unit,
    onConfirm: (Set<String>) -> Unit
) {
    var selected by remember(items) { mutableStateOf(emptySet<String>()) }

    // Arborescence aplatie : chaque élément est accompagné de sa profondeur
    val rows = remember(items) {
        val result = mutableListOf<Pair<Item, Int>>()
        val known = items.map { it.id }.toSet()

        fun walk(parentId: String?, depth: Int) {
            items.filter { it.parentId == parentId }
                .sortedWith(compareByDescending<Item> { it.isFolder }.thenBy { it.title.lowercase() })
                .forEach { item ->
                    result += item to depth
                    if (item.isFolder) walk(item.id, depth + 1)
                }
        }
        walk(null, 0)
        // Éléments dont le parent est absent du fichier : rattachés à la racine
        items.filter { it.parentId != null && it.parentId !in known }
            .forEach { result += it to 0 }
        result
    }

    fun descendantsOf(id: String): Set<String> {
        val result = mutableSetOf<String>()
        val queue = ArrayDeque(listOf(id))
        while (queue.isNotEmpty()) {
            val current = queue.removeFirst()
            items.filter { it.parentId == current }.forEach {
                if (result.add(it.id) && it.isFolder) queue.add(it.id)
            }
        }
        return result
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.padding(bottom = 4.dp)
                ) {
                    TextButton(onClick = { selected = items.map { it.id }.toSet() }) { Text("Tout") }
                    TextButton(onClick = { selected = emptySet() }) { Text("Rien") }
                    Text(
                        "${selected.size} sélectionné(s)",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 14.dp)
                    )
                }

                LazyColumn(modifier = Modifier.heightIn(max = 360.dp)) {
                    items(rows.size) { index ->
                        val (item, depth) = rows[index]
                        val checked = item.id in selected
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .toggleable(value = checked, role = Role.Checkbox) {
                                    selected = if (checked) {
                                        selected - item.id - descendantsOf(item.id)
                                    } else {
                                        selected + item.id + descendantsOf(item.id)
                                    }
                                }
                                .padding(start = (depth * 14).dp, top = 2.dp, bottom = 2.dp)
                        ) {
                            Checkbox(checked = checked, onCheckedChange = null)
                            Icon(
                                if (item.isFolder) Icons.Default.Folder else Icons.Default.Description,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary
                            )
                            Text(
                                "  " + item.title.ifBlank { "Sans titre" },
                                style = MaterialTheme.typography.bodyMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }
                    if (rows.isEmpty()) {
                        item {
                            Text(
                                "Aucun élément à afficher.",
                                style = MaterialTheme.typography.bodySmall,
                                modifier = Modifier.padding(vertical = 12.dp)
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = selected.isNotEmpty(),
                onClick = { onConfirm(selected) }
            ) { Text(confirmLabel) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler") } }
    )
}
