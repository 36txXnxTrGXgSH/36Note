package com.note36.app.widget

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.data.Item
import com.note36.app.ui.theme.Note36Theme
import com.note36.app.ui.theme.Palette
import kotlinx.coroutines.delay
import java.util.UUID

/**
 * La fenêtre d'édition posée **par-dessus le bureau**.
 *
 * ## Pourquoi elle existe
 * Un widget Android ne peut pas contenir de champ de saisie : `RemoteViews` n'accepte qu'une
 * liste fermée de vues, dont `EditText` ne fait pas partie. Ce n'est pas une limite de 36Note,
 * c'est la plateforme, et aucune astuce ne la contourne. Cette activité est ce qui s'en approche
 * le plus : une fenêtre translucide, sans barre ni transition d'application, qui laisse le
 * bureau et le widget **visibles derrière**. On corrige une ligne, on ferme, on n'a jamais eu
 * l'impression d'ouvrir une application.
 *
 * ## L'enregistrement est continu
 * Chaque frappe est écrite après une courte pause, exactement comme dans l'éditeur du téléphone.
 * Le dépôt prévient alors les widgets, et **le widget se met à jour derrière la fenêtre pendant
 * qu'on tape** : c'est là que se voit le « temps réel ». Fermer d'un geste écrit ce que la pause
 * n'avait pas encore enregistré, et tourner le téléphone ne vide pas le champ.
 *
 * ## Ce qu'elle refuse de faire
 * - Une note **protégée et verrouillée** : ni lecture ni écriture, on renvoie vers l'application.
 *   Le mot de passe ne se saisit pas ici, comme il ne se saisit pas dans le pont web.
 * - Une **ligne de tableau** : une cellule ne s'édite pas dans un champ d'une ligne, et deviner
 *   un découpage en colonnes à partir de texte libre détruirait le tableau. On ouvre 36Note.
 */
class QuickEditActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val app = application as Note36App
        val noteId = intent?.getStringExtra(NoteWidgetProvider.EXTRA_NOTE)
        val blocId = intent?.getStringExtra(NoteWidgetProvider.EXTRA_BLOC)
        val rang = intent?.getIntExtra(NoteWidgetProvider.EXTRA_RANG, 0) ?: 0
        val ajout = intent?.getBooleanExtra(NoteWidgetProvider.EXTRA_AJOUT, false) ?: false

        val note = app.repository.find(noteId)
        if (note == null || !note.isNote) {
            Toast.makeText(this, "Cette note n'existe plus.", Toast.LENGTH_SHORT).show()
            finish()
            return
        }
        if (app.access.isLocked(note)) {
            // Protégée : c'est l'application qui déverrouille, pas le bureau.
            ouvrirApplication(note)
            return
        }
        // Ligne de tableau : le clic est arrivé sans identité de bloc (voir NoteWidgetFactory).
        if (!ajout && blocId == null) {
            ouvrirApplication(note)
            return
        }

        val blocs = app.access.blocksOf(note)
        if (blocs == null) {
            ouvrirApplication(note)
            return
        }

        val depart = if (ajout) "" else {
            WidgetContent.lines(blocs)
                .firstOrNull { it.blockId == blocId && it.rang == rang }
                ?.brut
                // La ligne a disparu entre l'affichage du widget et le clic : plutôt que
                // d'écrire au hasard, on ouvre la note.
                ?: run { ouvrirApplication(note); return }
        }

        setContent {
            val themeMode by app.settings.themeMode.collectAsState()
            val dynamique by app.settings.dynamicColor.collectAsState()
            Note36Theme(themeMode = themeMode, dynamicColor = dynamique) {
                FenetreRapide(
                    titre = note.title.ifBlank { "Sans titre" },
                    accent = Palette.accent(note.colorIndex),
                    ajout = ajout,
                    depart = depart,
                    onTexte = { ancien, texte -> enregistrer(app, note, blocId, rang, ajout, ancien, texte) },
                    onOuvrirApplication = { ouvrirApplication(note) },
                    onFermer = { finish() }
                )
            }
        }
    }

    /**
     * Écrit le texte dans la note.
     *
     * Tout passe par `NoteAccess`, comme l'éditeur du téléphone et comme le pont web : c'est ce
     * qui garantit qu'une note protégée **ouverte** est réécrite chiffrée, et que les trois
     * chemins d'écriture ne se contredisent pas. `flushPendingEncrypt` force l'écriture tout de
     * suite : une fenêtre de bureau peut être fermée d'un geste, il n'y a pas de « plus tard ».
     *
     * Retourne `false` si rien n'a pu être écrit : note supprimée ou refermée, ou ligne modifiée
     * ailleurs ([ancien] n'est plus à sa place).
     */
    private fun enregistrer(
        app: Note36App,
        note: Item,
        blocId: String?,
        rang: Int,
        ajout: Boolean,
        ancien: String,
        texte: String
    ): Boolean {
        // Le contenu est relu à chaque enregistrement : la note a pu changer depuis le téléphone
        // ou depuis le pont web pendant que la fenêtre était ouverte.
        val actuels = app.access.blocksOf(app.repository.find(note.id) ?: return false) ?: return false
        val nouveaux = if (ajout) {
            WidgetContent.append(actuels, texte) { UUID.randomUUID().toString() }
        } else {
            WidgetContent.replaceLine(actuels, blocId ?: return false, rang, texte, ancien)
        }
        if (nouveaux == actuels) return false
        app.access.stageBlocks(note.id, nouveaux)
        app.access.flushPendingEncrypt()
        return true
    }

    private fun ouvrirApplication(note: Item) {
        startActivity(
            Intent(this, MainActivity::class.java).apply {
                action = MainActivity.ACTION_OUVRIR_NOTE
                putExtra(NoteWidgetProvider.EXTRA_NOTE, note.id)
                addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            }
        )
        finish()
    }
}

/**
 * Le contenu de la fenêtre.
 *
 * En mode ajout, le champ repart vide après chaque validation : on enchaîne « pain », « lait »,
 * « café » sans quitter le bureau, ce qui est le geste même d'une liste de courses.
 */
@Composable
private fun FenetreRapide(
    titre: String,
    accent: Color,
    ajout: Boolean,
    depart: String,
    onTexte: (ancien: String, texte: String) -> Boolean,
    onOuvrirApplication: () -> Unit,
    onFermer: () -> Unit
) {
    var valeur by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(depart, TextRange(depart.length)))
    }
    // Ce que la note contient à cet endroit, d'après cette fenêtre.
    var dernierEcrit by rememberSaveable { mutableStateOf(depart) }
    var enregistre by remember { mutableStateOf(false) }
    var refuse by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }

    // Le clavier tout de suite : la fenêtre n'existe que pour taper.
    LaunchedEffect(Unit) {
        delay(80)
        runCatching { focus.requestFocus() }
    }

    /*
     * Enregistrement différé.
     *
     * Réécrire la note à chaque caractère chiffrerait la note entière à chaque frappe ; attendre
     * la fermeture perdrait tout si le système reprenait la main. Une courte pause après la
     * dernière frappe est le même compromis que celui de l'éditeur du téléphone. Quitter la
     * fenêtre, de n'importe quelle façon, écrit ce que cette pause retenait encore.
     *
     * En mode ajout, rien n'est écrit avant validation : sinon chaque lettre de « pain »
     * ajouterait une ligne, puis la remplacerait.
     */
    fun ecrire() {
        if (ajout || valeur.text == dernierEcrit) return
        refuse = !onTexte(dernierEcrit, valeur.text)
        if (refuse) return
        dernierEcrit = valeur.text
        enregistre = true
    }
    LaunchedEffect(valeur.text) {
        delay(400)
        ecrire()
    }
    val cycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(cycle) {
        val alaSortie = LifecycleEventObserver { _, evenement ->
            if (evenement == Lifecycle.Event.ON_PAUSE) ecrire()
        }
        cycle.addObserver(alaSortie)
        onDispose { cycle.removeObserver(alaSortie) }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .padding(20.dp),
        contentAlignment = Alignment.Center
    ) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            tonalElevation = 6.dp,
            shadowElevation = 12.dp,
            color = MaterialTheme.colorScheme.surface,
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier
                    .padding(18.dp)
                    .imePadding(),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Box(
                        modifier = Modifier
                            .size(width = 5.dp, height = 24.dp)
                            .background(accent, RoundedCornerShape(3.dp))
                    )
                    Text(
                        titre,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        modifier = Modifier.weight(1f)
                    )
                }

                OutlinedTextField(
                    value = valeur,
                    onValueChange = { valeur = it },
                    label = { Text(if (ajout) "Nouvelle ligne" else "Modifier la ligne") },
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 96.dp, max = 260.dp)
                        .focusRequester(focus)
                )

                Text(
                    when {
                        refuse -> "Non enregistré : cette ligne a changé ailleurs, ou la note s'est refermée. Ouvrez 36Note."
                        ajout -> "La ligne s'ajoute à la fin de la note."
                        enregistre -> "Enregistré. Le widget est déjà à jour."
                        else -> "L'enregistrement se fait au fil de la frappe."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )

                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    TextButton(onClick = onOuvrirApplication) { Text("Ouvrir 36Note") }
                    Box(modifier = Modifier.weight(1f))
                    TextButton(onClick = onFermer) { Text(if (ajout) "Annuler" else "Fermer") }
                    if (ajout) {
                        TextButton(
                            onClick = {
                                if (valeur.text.isBlank()) return@TextButton
                                refuse = !onTexte("", valeur.text)
                                if (!refuse) valeur = TextFieldValue("")
                            }
                        ) { Text("Ajouter") }
                    }
                }
            }
        }
    }
}
