package com.note36.app

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.core.content.IntentCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.note36.app.data.Changelog
import com.note36.app.data.exchange.Exporter
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.IMPORT_REFUSE
import com.note36.app.ui.PENDING_IMPORT
import com.note36.app.ui.browser.BrowserScreen
import com.note36.app.ui.common.ConfirmDialog
import com.note36.app.ui.common.NouveautesDialog
import com.note36.app.ui.common.ImportConflictDialog
import com.note36.app.ui.editor.NoteEditorScreen
import com.note36.app.ui.settings.SettingsScreen
import com.note36.app.ui.theme.Note36Theme
import com.note36.app.util.AppForeground
import com.note36.app.web.WebBridge
import com.note36.app.util.ExpiryNotifier
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

class MainActivity : FragmentActivity() {

    companion object {
        /** Ouvrir directement une note : envoyé par le widget du bureau. */
        const val ACTION_OUVRIR_NOTE = "com.note36.app.OUVRIR_NOTE"
    }

    private var viewModelRef: NotesViewModel? = null

    /** Note à ouvrir dès l'affichage, demandée par le widget. */
    private var noteDemandee by mutableStateOf<String?>(null)

    /** Contenu reçu depuis une autre application (fichier .36note, Markdown, texte partagé). */
    private var pendingUri by mutableStateOf<Uri?>(null)
    private var pendingText by mutableStateOf<String?>(null)
    private var pendingTitle: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        handleIncoming(intent)

        setContent {
            val notesViewModel: NotesViewModel = viewModel()
            viewModelRef = notesViewModel

            val themeMode by notesViewModel.themeMode.collectAsState()
            val dynamicColor by notesViewModel.dynamicColor.collectAsState()

            // Suppression automatique des notes temporaires arrivées à expiration.
            // La boucle ne tourne que lorsque l'écran est visible : en arrière-plan, elle
            // réveillerait l'application toutes les 30 s pour rien.
            LaunchedEffect(Unit) {
                ExpiryNotifier.ensureChannel(this@MainActivity)
                notesViewModel.rescheduleExpiryReminders()
                this@MainActivity.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
                    while (true) {
                        notesViewModel.purgeExpired()
                        delay(30_000)
                    }
                }
            }

            /*
             * Les nouveautés de la version, une fois par version.
             *
             * Le calcul est fait une seule fois à l'ouverture et retenu : le relire à chaque
             * recomposition rouvrirait la fenêtre juste après sa fermeture, puisque c'est la
             * fermeture elle-même qui change l'état lu.
             */
            val application = applicationContext as Note36App
            val nouveautes = remember {
                Changelog.aAnnoncer(
                    versionActuelle = BuildConfig.VERSION_CODE,
                    derniereVue = application.settings.derniereVersionVue.value,
                    premiereInstallation = application.premiereInstallation
                )
            }
            var nouveautesVues by rememberSaveable { mutableStateOf(false) }

            /*
             * À la première installation, rien n'est annoncé — mais la version est tout de même
             * enregistrée. Sans cela, la mise à jour suivante croirait avoir affaire à
             * quelqu'un venu d'avant cette fenêtre.
             */
            LaunchedEffect(Unit) {
                if (nouveautes.isEmpty()) {
                    application.settings.setDerniereVersionVue(BuildConfig.VERSION_CODE)
                }
            }

            /*
             * Ouverture de la note demandée par le widget.
             *
             * Elle passe par le ViewModel, jamais par un raccourci : c'est lui qui note la
             * consultation, applique le reverrouillage automatique et sait qu'une note protégée
             * doit d'abord être déverrouillée. Une note effacée entre-temps est simplement
             * ignorée, et l'on reste sur l'explorateur.
             */
            LaunchedEffect(noteDemandee) {
                val demande = noteDemandee ?: return@LaunchedEffect
                noteDemandee = null
                val note = notesViewModel.find(demande)
                if (note != null && note.isNote) {
                    notesViewModel.openFolder(note.parentId)
                    notesViewModel.openNote(note.id)
                }
            }

            LaunchedEffect(pendingUri, pendingText) {
                val uri = pendingUri
                val text = pendingText
                when {
                    uri != null -> {
                        // Lecture hors du thread principal : le fichier peut venir du cloud.
                        val bytes = withContext(Dispatchers.IO) {
                            Exporter.readBytes(this@MainActivity, uri)
                        }
                        val name = withContext(Dispatchers.IO) { displayName(uri) }
                        val count = if (bytes == null) 0
                        else notesViewModel.importBytes(bytes, pendingTitle ?: name)
                        notifyImport(count)
                        pendingUri = null
                        pendingTitle = null
                    }

                    text != null -> {
                        val count = notesViewModel.importContent(text, pendingTitle)
                        notifyImport(count)
                        pendingText = null
                        pendingTitle = null
                    }
                }
            }

            Note36Theme(themeMode = themeMode, dynamicColor = dynamicColor) {
                Surface(
                    modifier = Modifier.fillMaxSize(),
                    color = MaterialTheme.colorScheme.background
                ) {
                    AppRoot(notesViewModel, this)

                    // À l'intérieur du thème : un dialogue posé au-dessus s'afficherait avec
                    // les couleurs par défaut de Material, pas celles de 36Note.
                    if (nouveautes.isNotEmpty() && !nouveautesVues) {
                        NouveautesDialog(
                            versions = nouveautes,
                            onFermer = {
                                nouveautesVues = true
                                application.settings.setDerniereVersionVue(BuildConfig.VERSION_CODE)
                            }
                        )
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncoming(intent)
    }

    override fun onResume() {
        super.onResume()
        viewModelRef?.purgeExpired()
    }

    override fun onStop() {
        super.onStop()
        viewModelRef?.flush()
        // Les éléments protégés se referment quand on quitte l'application — mais pas quand
        // c'est 36Note qui ouvre un sélecteur de fichiers, un partage ou un lien.
        if (AppForeground.consumeExpectation() || isChangingConfigurations) return
        /*
         * ⚠️ Exception : le pont web est ouvert.
         *
         * Consulter ses notes depuis un PC suppose de poser le téléphone — donc de quitter
         * l'application. Reverrouiller à cet instant retirerait du navigateur, en une seconde,
         * toute note protégée que l'on venait d'ouvrir : la fonction serait inutilisable pour
         * exactement le contenu qui justifie qu'on la sécurise.
         *
         * La contrepartie est explicite et payée ailleurs : la session dure alors le temps du
         * pont, pas celui de l'écran. Couper le pont — à la main, par la notification, ou par
         * l'extinction automatique au bout de trente minutes sans requête — reverrouille tout
         * (`WebBridgeService.refermerLesCoffres`). Et tant qu'il est ouvert, une notification
         * permanente le dit. Le réglage « Reverrouiller dès que je quitte la note ou le
         * dossier », lui, continue de s'appliquer normalement à la navigation.
         */
        if (WebBridge.estActif) return
        viewModelRef?.relockAll()
    }

    // ------------------------------------------------------------------ import externe

    private fun handleIncoming(intent: Intent?) {
        when (intent?.action) {
            // Le widget du bureau demande une note précise.
            ACTION_OUVRIR_NOTE -> {
                noteDemandee = intent.getStringExtra("note_id")
                setIntent(Intent(this, MainActivity::class.java))
                return
            }

            Intent.ACTION_VIEW -> intent.data?.let { pendingUri = it }

            Intent.ACTION_SEND -> {
                pendingTitle = intent.getStringExtra(Intent.EXTRA_SUBJECT)
                val uri = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                if (uri != null) pendingUri = uri
                else intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf { it.isNotBlank() }
                    ?.let { pendingText = it }
            }

            else -> return
        }
        // L'intention est consommée : une recréation de l'activité ne doit pas réimporter.
        setIntent(Intent(this, MainActivity::class.java))
    }

    private fun notifyImport(count: Int) {
        // L'utilisateur doit d'abord choisir quelle version conserver : rien à annoncer.
        // Import refusé (coffre fermé) : la boîte de dialogue d'importMessage l'explique déjà.
        if (count == PENDING_IMPORT || count == IMPORT_REFUSE) return
        if (count > 0) viewModelRef?.closeNote()
        val message = when {
            count <= 0 -> "Import impossible : contenu illisible ou dossier verrouillé"
            count == 1 -> "1 élément importé dans 36Note"
            else -> "$count éléments importés dans 36Note"
        }
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }

    private fun displayName(uri: Uri): String? = runCatching {
        contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (index >= 0 && cursor.moveToFirst()) cursor.getString(index) else null
        }
    }.getOrNull()
}

@Composable
private fun AppRoot(viewModel: NotesViewModel, activity: FragmentActivity) {
    BackHandler {
        if (!viewModel.navigateUp()) activity.finish()
    }

    val openNoteId = viewModel.openNoteId
    when {
        viewModel.showSettings -> SettingsScreen(viewModel)
        openNoteId != null -> NoteEditorScreen(viewModel, openNoteId, activity)
        else -> BrowserScreen(viewModel, activity)
    }

    // Choix de la version à conserver, quel que soit l'écran d'où vient l'import
    viewModel.pendingImport?.let { pending ->
        ImportConflictDialog(
            conflictCount = pending.conflicts,
            newCount = pending.newItems,
            onDismiss = { viewModel.cancelPendingImport() },
            onConfirm = { strategy -> viewModel.confirmPendingImport(strategy) }
        )
    }

    viewModel.importMessage?.let { message ->
        ConfirmDialog(
            title = "Import",
            message = message,
            confirmLabel = "D'accord",
            onDismiss = { viewModel.importMessage = null },
            onConfirm = { viewModel.importMessage = null }
        )
    }
}
