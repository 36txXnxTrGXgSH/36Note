package com.note36.app.ui.settings

import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.ui.semantics.Role
import java.util.Locale
import com.note36.app.data.Crypto
import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Sort
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.DeleteForever
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.GridView
import androidx.compose.material.icons.filled.HourglassBottom
import androidx.compose.material.icons.filled.ImportExport
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.NewReleases
import androidx.compose.material.icons.filled.Save
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Upload
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.note36.app.data.Changelog
import com.note36.app.data.Item
import com.note36.app.data.SortMode
import com.note36.app.data.ThemeMode
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.ImportRouter
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.common.ConfirmDialog
import com.note36.app.ui.common.NouveautesDialog
import com.note36.app.ui.common.SelectionDialog
import com.note36.app.util.AppForeground
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    viewModel: NotesViewModel,
    /** Demande où enregistrer une sauvegarde de ce nom ; `null` : toute la base. */
    enregistrer: (nom: String, choisis: Set<String>?) -> Unit
) {
    val themeMode by viewModel.themeMode.collectAsState()
    val dynamicColor by viewModel.dynamicColor.collectAsState()
    val gridView by viewModel.gridView.collectAsState()
    val items by viewModel.items.collectAsState()
    val immediateRelock by viewModel.immediateRelock.collectAsState()
    val sortMode by viewModel.sortMode.collectAsState()
    val blinkTemporary by viewModel.blinkTemporary.collectAsState()
    val notifyBeforeExpiry by viewModel.notifyBeforeExpiry.collectAsState()

    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var confirmDeleteAll by remember { mutableStateOf(false) }
    var exportSelection by remember { mutableStateOf(false) }
    var enregistrerSelection by remember { mutableStateOf(false) }
    /* 0 = fermé ; sinon le nombre de versions à dérouler. Voir le bouton « Nouveautés ». */
    var nouveautesOuvertes by remember { mutableStateOf(false) }
    var importCandidates by remember { mutableStateOf<ImportRouter.Outcome.Document?>(null) }
    var message by remember { mutableStateOf<String?>(null) }

    val notificationPermission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        viewModel.setNotifyBeforeExpiry(granted)
        if (!granted) message = "Notifications refusées : l'alerte ne pourra pas s'afficher."
    }

    // Une base avec ses photos prend quelques secondes : on n'en lance pas deux.
    val libre = viewModel.travailEnCours == null
    fun partager(nom: String, choisis: Set<String>?) {
        scope.launch {
            message = viewModel.occupe("Préparation de la sauvegarde…") {
                Exporter.partagerSauvegarde(context, nom) { viewModel.ecrireSauvegarde(it, choisis) }
            }
        }
    }

    val backupPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                when (val lu = viewModel.occupe("Lecture du fichier…") { viewModel.lireFichier(uri) }) {
                    is ImportRouter.Outcome.Document -> importCandidates = lu
                    ImportRouter.Outcome.TropGros -> Unit // Déjà dit par le ViewModel.
                    else -> message = "Fichier de sauvegarde illisible."
                }
            }
        }
    }

    if (message != null) {
        ConfirmDialog(
            title = "Sauvegarde",
            message = message.orEmpty(),
            confirmLabel = "D'accord",
            seulBouton = true,
            onDismiss = { message = null },
            onConfirm = { message = null }
        )
    }

    if (nouveautesOuvertes) {
        /*
         * Rouvrir la fenêtre des nouveautés à la demande.
         *
         * Elle déroule ici **tout** l'historique, et non la seule version installée : c'est le
         * geste de quelqu'un qui cherche quand telle fonction est apparue, pas de quelqu'un qui
         * vient de mettre à jour.
         */
        NouveautesDialog(
            versions = Changelog.versions,
            onFermer = { nouveautesOuvertes = false }
        )
    }

    if (enregistrerSelection) {
        SelectionDialog(
            title = "Que faut-il enregistrer ?",
            items = items,
            confirmLabel = "Choisir le dossier…",
            onDismiss = { enregistrerSelection = false },
            onConfirm = { chosen ->
                enregistrerSelection = false
                enregistrer(Exporter.safeFileName("36Note-selection", "36note"), chosen.takeIf { it.size != items.size })
            }
        )
    }

    if (exportSelection) {
        SelectionDialog(
            title = "Que faut-il sauvegarder ?",
            items = items,
            confirmLabel = "Exporter",
            onDismiss = { exportSelection = false },
            onConfirm = { chosen ->
                exportSelection = false
                partager("36Note-selection.36note", chosen)
            }
        )
    }

    importCandidates?.let { candidates ->
        SelectionDialog(
            title = "Que faut-il ajouter à vos notes ?",
            items = candidates.items,
            confirmLabel = "Importer",
            onDismiss = {
                candidates.images?.oublier()
                importCandidates = null
            },
            onConfirm = { chosen ->
                importCandidates = null
                viewModel.lancerImport(candidates, chosen)
            }
        )
    }

    if (confirmDeleteAll) {
        ConfirmDialog(
            title = "Tout supprimer ?",
            message = "Toutes les notes et tous les dossiers, y compris les éléments protégés, " +
                "seront définitivement effacés de cet appareil. Cette action est irréversible.",
            confirmLabel = "Tout supprimer",
            onDismiss = { confirmDeleteAll = false },
            onConfirm = {
                viewModel.deleteEverything()
                confirmDeleteAll = false
            }
        )
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Réglages") },
                navigationIcon = {
                    IconButton(onClick = { viewModel.showSettings = false }) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Retour")
                    }
                }
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            SectionTitle("Apparence", Icons.Default.DarkMode)
            Text("Thème", style = MaterialTheme.typography.bodyMedium)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ThemeChip("Système", themeMode == ThemeMode.SYSTEM) { viewModel.setThemeMode(ThemeMode.SYSTEM) }
                ThemeChip("Clair", themeMode == ThemeMode.LIGHT) { viewModel.setThemeMode(ThemeMode.LIGHT) }
                ThemeChip("Sombre", themeMode == ThemeMode.DARK) { viewModel.setThemeMode(ThemeMode.DARK) }
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                SwitchRow(
                    label = "Couleurs dynamiques du système",
                    checked = dynamicColor,
                    onChange = { viewModel.setDynamicColor(it) }
                )
            }

            SwitchRow(
                label = "Affichage en grille",
                checked = gridView,
                onChange = { viewModel.setGridView(it) }
            )


            HorizontalDivider()

            SectionTitle("Organisation", Icons.AutoMirrored.Filled.Sort)
            Text("Ordre d'affichage", style = MaterialTheme.typography.bodyMedium)
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                SortMode.entries.forEach { mode ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(selected = sortMode == mode, role = Role.RadioButton) { viewModel.setSortMode(mode) }
                    ) {
                        RadioButton(
                            selected = sortMode == mode,
                            onClick = null,
                            modifier = Modifier.minimumInteractiveComponentSize()
                        )
                        Text(mode.label, style = MaterialTheme.typography.bodyMedium)
                    }
                }
            }
            Text(
                if (sortMode == SortMode.MANUAL)
                    "Utilisez le bouton de réorganisation dans la barre du haut, puis maintenez " +
                        "une ligne appuyée pour la faire glisser."
                else
                    "« Récent » tient compte de la dernière modification comme de la dernière consultation.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                "Les dossiers restent toujours affichés avant les notes.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )

            HorizontalDivider()

            SectionTitle("Notes temporaires", Icons.Default.HourglassBottom)
            SwitchRow(
                label = "Me prévenir 1 h avant l'expiration",
                checked = notifyBeforeExpiry,
                onChange = { enabled ->
                    if (enabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
                    } else {
                        viewModel.setNotifyBeforeExpiry(enabled)
                    }
                }
            )
            Text(
                "Aucune alerte pour les notes créées pour une heure ou moins : elle arriverait " +
                    "en même temps que la note.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            SwitchRow(
                label = "Faire clignoter lentement leurs tuiles",
                checked = blinkTemporary,
                onChange = { viewModel.setBlinkTemporary(it) }
            )

            HorizontalDivider()

            SectionTitle("Sécurité", Icons.Default.Lock)
            Text(
                "Les notes protégées sont chiffrées en AES-256 avec une clé dérivée de votre mot de passe " +
                    "(PBKDF2, ${"%,d".format(Locale.FRENCH, Crypto.PBKDF2_ITERATIONS)} itérations). Le mot de passe n'est jamais enregistré. " +
                    "Le déverrouillage biométrique s'appuie sur le Keystore matériel de l'appareil.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )

            Text("Quand les éléments se reverrouillent-ils ?", style = MaterialTheme.typography.bodyMedium)
            Text(
                "Par défaut : à la fermeture de l'application, ou avec le bouton ci-dessous.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            SwitchRow(
                label = "Reverrouiller dès que je quitte la note ou le dossier",
                checked = immediateRelock,
                onChange = { viewModel.setImmediateRelock(it) }
            )
            Text(
                if (immediateRelock)
                    "Actif : chaque note ou dossier protégé se referme dès que vous en sortez."
                else
                    "Inactif : les éléments ouverts le restent pendant l'utilisation de l'application. " +
                        "Ce réglage s'applique à tout ; un élément peut aussi être configuré " +
                        "individuellement par appui long → Mode de reverrouillage.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )

            Button(onClick = { viewModel.relockAll() }, modifier = Modifier.fillMaxWidth()) {
                Text("Reverrouiller tous les éléments protégés")
            }

            HorizontalDivider()

            SectionTitle("Consulter depuis un PC", Icons.Default.Computer)
            WebBridgeSection(viewModel)

            HorizontalDivider()

            SectionTitle("Partage depuis d'autres applications", Icons.Default.Share)
            val apercuLiens by viewModel.apercuLiens.collectAsState()
            SwitchRow(
                label = "Proposer l'aperçu des liens partagés",
                checked = apercuLiens,
                onChange = { viewModel.setApercuLiens(it) }
            )
            Text(
                "Actif : à chaque lien partagé vers 36Note, une question propose d'ajouter l'image " +
                    "de l'article ou la vignette de la vidéo. Répondre Oui fait interroger le site du " +
                    "lien — la seule connexion que 36Note établit vers Internet. Désactivé : la " +
                    "question n'est plus posée, seuls le texte et l'adresse sont ajoutés.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Text(
                "Pour placer 36Note en tête du menu de partage : appui long sur 36Note dans ce menu, " +
                    "puis « Épingler ». Les notes où vous partagez souvent y apparaissent aussi " +
                    "directement (Android 10 et plus), sauf les notes protégées.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )

            HorizontalDivider()

            SectionTitle("Contenu", Icons.Default.GridView)
            val folders = items.count { it.isFolder }
            val notes = items.count { it.isNote }
            val temporary = items.count { it.expiresAt != null }
            val protectedCount = items.count { it.isProtected }
            Text("$folders dossier(s) · $notes note(s)", style = MaterialTheme.typography.bodyMedium)
            Text(
                "$temporary élément(s) temporaire(s) · $protectedCount protégé(s)",
                style = MaterialTheme.typography.bodyMedium
            )
            Text(
                "Les éléments temporaires sont supprimés automatiquement dès que leur délai est écoulé.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )

            HorizontalDivider()

            SectionTitle("Sauvegarde et transfert", Icons.Default.ImportExport)
            Text(
                "Le fichier .36note contient l'arborescence, les couleurs, les tableaux et les notes " +
                    "protégées (toujours chiffrées). Transférez-le vers un autre téléphone par " +
                    "la messagerie, le cloud ou un câble.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Button(
                onClick = { partager("36Note-sauvegarde.36note", null) },
                enabled = libre,
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.Upload, contentDescription = null)
                Text("  Partager toute la base")
            }
            OutlinedButton(
                onClick = { exportSelection = true },
                enabled = libre && items.isNotEmpty(),
                modifier = Modifier.fillMaxWidth()
            ) { Text("Partager une sélection…") }

            Text(
                "Ou enregistrer directement sur le téléphone, dans le dossier de votre choix :",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            OutlinedButton(
                onClick = { enregistrer(Exporter.safeFileName("36Note-sauvegarde", "36note"), null) },
                enabled = libre,
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.Save, contentDescription = null)
                Text("  Enregistrer toute la base dans un dossier…")
            }
            OutlinedButton(
                onClick = { enregistrerSelection = true },
                enabled = libre && items.isNotEmpty(),
                modifier = Modifier.fillMaxWidth()
            ) { Text("Enregistrer une sélection dans un dossier…") }
            OutlinedButton(
                onClick = {
                    backupPicker.launch(arrayOf("*/*"))
                    // Après le lancement seulement : un échec laisserait sinon le drapeau
                    // armé et ferait sauter le reverrouillage automatique suivant.
                    AppForeground.expectExternalActivity()
                },
                enabled = libre,
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.Download, contentDescription = null)
                Text("  Importer depuis un fichier…")
            }

            HorizontalDivider()

            Button(
                onClick = { confirmDeleteAll = true },
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.errorContainer,
                    contentColor = MaterialTheme.colorScheme.onErrorContainer
                ),
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.DeleteForever, contentDescription = null)
                Text("  Supprimer toutes les notes et dossiers")
            }

            HorizontalDivider()

            SectionTitle("À propos", Icons.Default.NewReleases)
            Text(
                "Version ${com.note36.app.BuildConfig.VERSION_NAME}",
                style = MaterialTheme.typography.bodyMedium
            )
            OutlinedButton(
                onClick = { nouveautesOuvertes = true },
                modifier = Modifier.fillMaxWidth()
            ) { Text("Nouveautés de cette version…") }

            Text(
                "36Note — vos notes restent sur votre appareil. " +
                    "Le format .36note permet de les transférer vers un autre téléphone Android, " +
                    "et l'export Markdown (.md) s'ouvre sur Windows, macOS ou Linux.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
    }
}

@Composable
private fun SectionTitle(title: String, icon: androidx.compose.ui.graphics.vector.ImageVector) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
        Text(
            "  $title",
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary
        )
    }
}

@Composable
private fun ThemeChip(label: String, selected: Boolean, onClick: () -> Unit) {
    FilterChip(selected = selected, onClick = onClick, label = { Text(label) })
}

@Composable
private fun SwitchRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = null, modifier = Modifier.minimumInteractiveComponentSize())
    }
}
