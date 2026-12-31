package com.note36.app.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.note36.app.data.exchange.MergeStrategy

/**
 * Demandé quand la sauvegarde contient des dossiers ou des notes déjà présents :
 * l'utilisateur choisit quelle version conserver.
 */
@Composable
fun ImportConflictDialog(
    conflictCount: Int,
    newCount: Int,
    onDismiss: () -> Unit,
    onConfirm: (MergeStrategy) -> Unit
) {
    var strategy by remember { mutableStateOf(MergeStrategy.NEWEST) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Éléments déjà présents") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    buildString {
                        append(
                            if (conflictCount == 1) "1 élément de la sauvegarde existe déjà sur cet appareil"
                            else "$conflictCount éléments de la sauvegarde existent déjà sur cet appareil"
                        )
                        if (newCount > 0) {
                            append(
                                if (newCount == 1) ", et 1 est nouveau."
                                else ", et $newCount sont nouveaux."
                            )
                        } else {
                            append(".")
                        }
                    },
                    style = MaterialTheme.typography.bodyMedium
                )
                Text(
                    "Que faire des éléments en double ? Les nouveaux seront ajoutés dans tous les cas.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )

                MergeStrategy.entries.forEach { candidate ->
                    Row(
                        verticalAlignment = Alignment.Top,
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(selected = strategy == candidate, role = Role.RadioButton) { strategy = candidate }
                            .padding(vertical = 2.dp)
                    ) {
                        RadioButton(
                            selected = strategy == candidate,
                            onClick = null,
                            modifier = Modifier.minimumInteractiveComponentSize()
                        )
                        Column(Modifier.padding(start = 4.dp)) {
                            Text(candidate.label, style = MaterialTheme.typography.bodyMedium)
                            Text(
                                candidate.detail,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }

                Text(
                    "Les éléments protégés par mot de passe ne sont jamais écrasés : " +
                        "s'ils diffèrent, la version importée est ajoutée à côté.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        },
        confirmButton = { TextButton(onClick = { onConfirm(strategy) }) { Text("Importer") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler") } }
    )
}
