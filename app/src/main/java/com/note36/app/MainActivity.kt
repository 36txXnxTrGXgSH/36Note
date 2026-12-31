package com.note36.app

import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.note36.app.data.Changelog
import com.note36.app.data.NotesRepository
import com.note36.app.data.exchange.Exporter
import com.note36.app.ui.NotesViewModel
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
        // Une activité recréée par Android reçoit de nouveau l'intention d'origine, déjà traitée.
        if (savedInstanceState == null) handleIncoming(intent)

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
                    notesViewModel.showSettings = false
                    notesViewModel.openFolder(note.parentId)
                    notesViewModel.openNote(note.id)
                }
            }

            LaunchedEffect(pendingUri, pendingText) {
                val titre = pendingTitle
                pendingUri?.let { uri ->
                    val fournisseur = applicationContext.contentResolver
                    notesViewModel.lancerImport(uri, fermerLaNote = true) { titre ?: displayName(fournisseur, uri) }
                }
                pendingText?.let { notesViewModel.lancerImport(it, titre) }
                pendingUri = null
                pendingText = null
                pendingTitle = null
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
        // De retour, que l'écran ait été caché ou non : le menu de partage d'Android ne le couvre
        // pas entièrement. La prochaine sortie est une vraie sortie, qui referme les coffres.
        AppForeground.consumeExpectation()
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

    private fun displayName(fournisseur: ContentResolver, uri: Uri): String? = runCatching {
        fournisseur.query(uri, null, null, null, null)?.use { cursor ->
            val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (index >= 0 && cursor.moveToFirst()) cursor.getString(index) else null
        }
    }.getOrNull()
}

/**
 * Dit que les notes ne s'enregistrent plus, ou que leur fichier était abîmé au démarrage.
 *
 * Sans cet avis, tout s'affiche normalement alors que rien n'est écrit : on s'en aperçoit une fois
 * l'application fermée, trop tard.
 */
@Composable
private fun AvisEnregistrement(repository: NotesRepository) {
    val echec by repository.echecEcriture.collectAsState()
    var echecLu by remember(echec) { mutableStateOf(false) }
    if (echec && !echecLu) {
        ConfirmDialog(
            title = "Vos notes ne s'enregistrent plus",
            message = "Le téléphone refuse l'écriture, sans doute faute de place. Libérez de la place " +
                "sans fermer 36Note : l'enregistrement reprend tout seul.",
            confirmLabel = "D'accord",
            seulBouton = true,
            onDismiss = { echecLu = true },
            onConfirm = { echecLu = true }
        )
    }

    var fichierLu by rememberSaveable { mutableStateOf(false) }
    if (repository.fichierIllisible && !fichierLu) {
        ConfirmDialog(
            title = "Fichier de notes abîmé",
            message = "36Note n'a pas pu relire vos notes telles qu'elles étaient et a repris la dernière " +
                "copie lisible, s'il y en avait une. Le fichier abîmé est gardé sur ce téléphone. " +
                "Si vous synchronisez avec un PC, il rendra les notes qui manquent ici.",
            confirmLabel = "D'accord",
            seulBouton = true,
            onDismiss = { fichierLu = true },
            onConfirm = { fichierLu = true }
        )
    }
}

@Composable
private fun AppRoot(viewModel: NotesViewModel, activity: FragmentActivity) {
    BackHandler {
        if (!viewModel.navigateUp()) activity.finish()
    }

    /*
     * Enregistrement d'une sauvegarde dans un dossier choisi : `CreateDocument` ouvre le sélecteur du
     * système, et l'application reçoit une URI valable pour cette seule écriture. Aucune permission de
     * stockage n'est demandée.
     *
     * Ici, et non dans les Réglages : Android peut fermer 36Note pendant que le sélecteur est ouvert, et
     * au retour les Réglages ne le sont plus. Personne ne recevrait la réponse, il resterait un fichier
     * vide. Seule la petite liste des éléments choisis survit (`null` : toute la base).
     */
    var aEnregistrer by rememberSaveable { mutableStateOf<ArrayList<String>?>(null) }
    val enregistreur = rememberLauncherForActivityResult(
        // Pas `application/json` : Android ajouterait « .json » au nom, et le PC n'y reconnaîtrait plus
        // une sauvegarde.
        ActivityResultContracts.CreateDocument("application/octet-stream")
    ) { uri ->
        val choisis = aEnregistrer?.toSet()
        aEnregistrer = null
        if (uri != null) viewModel.enregistrerSauvegarde(uri, choisis) // `null` : l'utilisateur a renoncé.
    }

    val openNoteId = viewModel.openNoteId
    when {
        viewModel.showSettings -> SettingsScreen(viewModel, enregistrer = { nom, choisis ->
            aEnregistrer = choisis?.let { ArrayList(it) }
            enregistreur.launch(nom)
            AppForeground.expectExternalActivity()
        })
        openNoteId != null -> NoteEditorScreen(viewModel, openNoteId, activity)
        else -> BrowserScreen(viewModel, activity)
    }

    AvisEnregistrement((activity.applicationContext as Note36App).repository)

    /*
     * Android photographie l'écran pour la liste des applications récentes au moment où l'on sort.
     * Les coffres se referment juste après, mais l'image, elle, resterait. Avant Android 13, il n'y
     * a pas de réglage pour cette seule image : les captures d'écran sont alors refusées aussi,
     * tant qu'un coffre est ouvert.
     */
    val coffreOuvert = viewModel.unlockedIds.isNotEmpty()
    SideEffect {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            activity.setRecentsScreenshotEnabled(!coffreOuvert)
        } else if (coffreOuvert) {
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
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
            seulBouton = true,
            onDismiss = { viewModel.importMessage = null },
            onConfirm = { viewModel.importMessage = null }
        )
    }

    viewModel.sauvegardeMessage?.let { message ->
        ConfirmDialog(
            title = "Sauvegarde",
            message = message,
            confirmLabel = "D'accord",
            seulBouton = true,
            onDismiss = { viewModel.sauvegardeMessage = null },
            onConfirm = { viewModel.sauvegardeMessage = null }
        )
    }

    LaunchedEffect(viewModel.annonce) {
        viewModel.annonce?.let { Toast.makeText(activity, it, Toast.LENGTH_LONG).show() }
        viewModel.annonce = null
    }

    viewModel.travailEnCours?.let { BandeauTravail(it) }
}

/** Un import ou une sauvegarde en cours : on le voit, et on peut continuer à se servir de 36Note. */
@Composable
private fun BandeauTravail(texte: String) {
    Box(
        Modifier
            .fillMaxSize()
            .navigationBarsPadding()
            .padding(16.dp),
        contentAlignment = Alignment.BottomCenter
    ) {
        Surface(
            shape = MaterialTheme.shapes.medium,
            color = MaterialTheme.colorScheme.inverseSurface,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
        ) {
            Row(
                Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = MaterialTheme.colorScheme.inverseOnSurface)
                Text(texte, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
