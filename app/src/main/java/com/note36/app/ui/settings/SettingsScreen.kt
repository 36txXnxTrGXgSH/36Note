package com.note36.app.ui.settings

import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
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
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.IMPORT_REFUSE
import com.note36.app.ui.PENDING_IMPORT
import com.note36.app.ui.common.ConfirmDialog
import com.note36.app.ui.common.NouveautesDialog
import com.note36.app.ui.common.SelectionDialog
import com.note36.app.util.AppForeground
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(viewModel: NotesViewModel) {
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
    var importCandidates by remember { mutableStateOf<List<Item>>(emptyList()) }
    var message by remember { mutableStateOf<String?>(null) }

    val notificationPermission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        viewModel.setNotifyBeforeExpiry(granted)
        if (!granted) message = "Notifications refusées : l'alerte ne pourra pas s'afficher."
    }

    /*
     * Enregistrement dans un dossier choisi.
     *
     * `CreateDocument` ouvre le sélecteur du système : l'utilisateur désigne l'emplacement et le
     * nom, et l'application reçoit une URI valable pour cette écriture-là. Aucune permission de
     * stockage n'est demandée, et 36Note n'obtient aucun droit permanent sur le disque.
     *
     * Le contenu à écrire est préparé **avant** d'ouvrir le sélecteur et retenu ici : le
     * rappel arrive après un aller-retour par une autre application, et l'état de l'écran a pu
     * être recomposé entre-temps.
     */
    var contenuAEnregistrer by remember { mutableStateOf<String?>(null) }
    val enregistreur = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/json")
    ) { uri ->
        val contenu = contenuAEnregistrer
        contenuAEnregistrer = null
        message = when {
            uri == null -> null  // L'utilisateur a renoncé : rien à annoncer.
            contenu == null -> "Rien à enregistrer."
            Exporter.writeToUri(context, uri, contenu) -> "Sauvegarde enregistrée."
            // Un échec doit se dire : une sauvegarde qu'on croit faite est pire qu'une
            // sauvegarde ratée.
            else -> "Enregistrement impossible à cet emplacement."
        }
    }

    val backupPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                val content = withContext(Dispatchers.IO) { Exporter.readText(context, uri) }
                val parsed = if (content != null) viewModel.previewBackup(content) else emptyList()
                if (parsed.isEmpty()) message = "Fichier de sauvegarde illisible."
                else importCandidates = parsed
            }
        }
    }

    if (message != null) {
        ConfirmDialog(
            title = "Sauvegarde",
            message = message.orEmpty(),
            confirmLabel = "D'accord",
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
                contenuAEnregistrer = viewModel.exportedSelection(chosen)
                enregistreur.launch(Exporter.safeFileName("36Note-selection", "36note"))
                AppForeground.expectExternalActivity()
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
                Exporter.shareAsFile(
                    context,
                    "36Note-selection.36note",
                    viewModel.exportedSelection(chosen),
                    "application/json"
                )
            }
        )
    }

    if (importCandidates.isNotEmpty()) {
        SelectionDialog(
            title = "Que faut-il ajouter à vos notes ?",
            items = importCandidates,
            confirmLabel = "Importer",
            onDismiss = { importCandidates = emptyList() },
            onConfirm = { chosen ->
                val candidates = importCandidates
                importCandidates = emptyList()
                scope.launch {
                    val count = viewModel.importParsed(candidates, chosen)
                    // PENDING_IMPORT : la question du choix de version est posée par-dessus
                    message = when {
                        count == PENDING_IMPORT || count == IMPORT_REFUSE -> null
                        count > 0 -> "$count élément(s) ajouté(s) ou mis à jour."
                        else -> "Rien de nouveau à importer."
                    }
                }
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
                            .clickable { viewModel.setSortMode(mode) }
                    ) {
                        RadioButton(selected = sortMode == mode, onClick = { viewModel.setSortMode(mode) })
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
                    "(PBKDF2, 120 000 itérations). Le mot de passe n'est jamais enregistré. " +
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
                onClick = {
                    Exporter.shareAsFile(
                        context,
                        "36Note-sauvegarde.36note",
                        viewModel.exportedBackup(),
                        "application/json"
                    )
                },
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.Upload, contentDescription = null)
                Text("  Partager toute la base")
            }
            OutlinedButton(
                onClick = { exportSelection = true },
                enabled = items.isNotEmpty(),
                modifier = Modifier.fillMaxWidth()
            ) { Text("Partager une sélection…") }

            Text(
                "Ou enregistrer directement sur le téléphone, dans le dossier de votre choix :",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            OutlinedButton(
                onClick = {
                    contenuAEnregistrer = viewModel.exportedBackup()
                    enregistreur.launch(Exporter.safeFileName("36Note-sauvegarde", "36note"))
                    AppForeground.expectExternalActivity()
                },
                modifier = Modifier.fillMaxWidth()
            ) {
                Icon(Icons.Default.Save, contentDescription = null)
                Text("  Enregistrer toute la base dans un dossier…")
            }
            OutlinedButton(
                onClick = { enregistrerSelection = true },
                enabled = items.isNotEmpty(),
                modifier = Modifier.fillMaxWidth()
            ) { Text("Enregistrer une sélection dans un dossier…") }
            OutlinedButton(
                onClick = {
                    backupPicker.launch(arrayOf("*/*"))
                    // Après le lancement seulement : un échec laisserait sinon le drapeau
                    // armé et ferait sauter le reverrouillage automatique suivant.
                    AppForeground.expectExternalActivity()
                },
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
        modifier = Modifier.fillMaxWidth()
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = onChange)
    }
}
