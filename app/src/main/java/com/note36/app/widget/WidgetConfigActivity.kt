package com.note36.app.widget

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.note36.app.Note36App
import com.note36.app.data.Item
import com.note36.app.ui.theme.Note36Theme
import com.note36.app.ui.theme.Palette

/**
 * Choix de la note affichée, au moment où l'on pose le widget.
 *
 * ## Deux règles imposées par Android, et ce qu'elles coûtent si on les rate
 * 1. **Le résultat par défaut est `RESULT_CANCELED`**, posé avant tout le reste. Sans cela, un
 *    retour arrière pendant le choix laisse un widget posé sur le bureau sans note associée : une
 *    case morte que l'utilisateur ne peut que supprimer.
 * 2. **Le résultat doit reporter `EXTRA_APPWIDGET_ID`.** Le lanceur ne devine pas de quel widget
 *    on lui parle ; sans cet extra, il annule la pose alors que la configuration a réussi.
 */
class WidgetConfigActivity : ComponentActivity() {

    private var widgetId = AppWidgetManager.INVALID_APPWIDGET_ID

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Règle 1 : avant toute chose.
        setResult(Activity.RESULT_CANCELED)

        widgetId = intent?.extras?.getInt(
            AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID
        ) ?: AppWidgetManager.INVALID_APPWIDGET_ID

        if (widgetId == AppWidgetManager.INVALID_APPWIDGET_ID) {
            finish()
            return
        }

        val app = application as Note36App
        enableEdgeToEdge()
        setContent {
            val themeMode by app.settings.themeMode.collectAsState()
            val dynamique by app.settings.dynamicColor.collectAsState()
            Note36Theme(themeMode = themeMode, dynamicColor = dynamique) {
                Surface(
                    modifier = Modifier.fillMaxSize(),
                    color = MaterialTheme.colorScheme.background
                ) {
                    ChoixDeNote(
                        notes = app.repository.items.value,
                        cheminDe = { item -> chemin(app, item) },
                        verrouillee = { item -> app.access.isLocked(item) },
                        onChoisir = ::choisir
                    )
                }
            }
        }
    }

    private fun choisir(note: Item) {
        WidgetPrefs.setNoteId(this, widgetId, note.id)
        val manager = AppWidgetManager.getInstance(this)
        // Le widget est dessiné maintenant : le lanceur, lui, ne provoquera pas de premier
        // `onUpdate` après une configuration réussie sur toutes les versions d'Android. Compter
        // dessus donnerait un widget vide jusqu'au premier changement de note.
        NoteWidgetProvider.redessiner(this, manager, intArrayOf(widgetId))
        manager.notifyAppWidgetViewDataChanged(widgetId, com.note36.app.R.id.widget_liste)

        setResult(
            Activity.RESULT_OK,
            Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId)
        )
        finish()
    }

    /** Chemin lisible du dossier qui contient la note, pour distinguer deux titres identiques. */
    private fun chemin(app: Note36App, item: Item): String {
        val morceaux = mutableListOf<String>()
        var parent = app.repository.find(item.parentId)
        val vus = mutableSetOf<String>()
        while (parent != null && vus.add(parent.id)) {
            morceaux.add(0, parent.title.ifBlank { "Sans titre" })
            parent = app.repository.find(parent.parentId)
        }
        return morceaux.joinToString(" / ")
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ChoixDeNote(
    notes: List<Item>,
    cheminDe: (Item) -> String,
    verrouillee: (Item) -> Boolean,
    onChoisir: (Item) -> Unit
) {
    var recherche by remember { mutableStateOf("") }
    val visibles = remember(notes, recherche) {
        notes.filter { it.isNote }
            .filter { recherche.isBlank() || it.title.contains(recherche, ignoreCase = true) }
            .sortedWith(compareByDescending<Item> { it.pinned }.thenByDescending { it.lastActivity })
    }

    Scaffold(
        topBar = { TopAppBar(title = { Text("Quelle note afficher ?") }) }
    ) { marges ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(marges)
                .padding(horizontal = 16.dp)
        ) {
            OutlinedTextField(
                value = recherche,
                onValueChange = { recherche = it },
                label = { Text("Rechercher") },
                singleLine = true,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 8.dp)
            )

            if (visibles.isEmpty()) {
                Text(
                    if (notes.none { it.isNote })
                        "Aucune note pour l'instant. Créez-en une dans 36Note, puis reposez le widget."
                    else "Aucun titre ne correspond.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(vertical = 24.dp)
                )
                return@Column
            }

            LazyColumn {
                items(visibles, key = { it.id }) { note ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onChoisir(note) }
                            .padding(vertical = 12.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(width = 5.dp, height = 34.dp)
                                .background(
                                    Palette.accent(note.colorIndex),
                                    RoundedCornerShape(3.dp)
                                )
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                note.title.ifBlank { "Sans titre" },
                                style = MaterialTheme.typography.bodyLarge
                            )
                            val dossier = cheminDe(note)
                            if (dossier.isNotBlank()) {
                                Text(
                                    dossier,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                        }
                        if (note.isProtected) {
                            Text(
                                if (verrouillee(note)) "🔒" else "🔓",
                                style = MaterialTheme.typography.bodyMedium
                            )
                        }
                    }
                    HorizontalDivider()
                }
            }
        }
    }
}
