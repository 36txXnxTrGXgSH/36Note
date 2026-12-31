package com.note36.app.ui.settings

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.note36.app.ui.NotesViewModel
import com.note36.app.web.WebBridge
import com.note36.app.web.WebBridgeService
import kotlinx.coroutines.delay

/**
 * Réglages du pont web : allumer, afficher l'adresse et le code, couper.
 *
 * ## Pourquoi tant de texte à l'écran
 * Ouvrir ce pont change deux promesses de 36Note, et l'utilisateur doit les lire au moment où il
 * décide, pas dans un fichier :
 *
 * 1. **La liaison n'est pas chiffrée.** Sur un Wi-Fi partagé, une autre machine peut lire ce qui
 *    passe. En câble USB ou en Bluetooth, la liaison est point à point et personne d'autre ne s'y
 *    trouve : c'est pour cela que ces deux adresses sont affichées en premier.
 * 2. **Les notes protégées ouvertes le restent tant que le pont tourne**, même écran éteint.
 *    Sans cette exception, poser le téléphone couperait le PC de tout contenu protégé ; avec
 *    elle, la session dure le temps du pont. Couper le pont referme tout.
 */
@Composable
fun WebBridgeSection(viewModel: NotesViewModel) {
    val context = LocalContext.current
    val etat by WebBridge.etat.collectAsState()
    val webEdit by viewModel.webEdit.collectAsState()
    val syncReseau by viewModel.syncReseau.collectAsState()
    var confirmerSyncReseau by remember { mutableStateOf(false) }

    val notificationPermission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { WebBridgeService.demarrer(context) }

    // Le service ne republie son état que toutes les trente secondes : trop lent pour voir
    // apparaître « 1 navigateur connecté » pendant qu'on regarde l'écran. Tant que cet écran est
    // affiché, on rafraîchit plus souvent — et la boucle s'arrête avec lui.
    LaunchedEffect(etat.actif) {
        while (etat.actif) {
            delay(2_000)
            WebBridge.publier(context, erreur = null)
        }
    }

    SwitchRowPont(
        label = "Ouvrir l'accès depuis un PC",
        checked = etat.actif,
        onChange = { demande ->
            if (!demande) {
                WebBridgeService.arreter(context)
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                // Le service au premier plan a besoin d'afficher sa notification. On la demande
                // avant de démarrer, et on démarre dans tous les cas : un refus n'empêche pas le
                // pont de fonctionner, il le rend seulement moins visible.
                notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
            } else {
                WebBridgeService.demarrer(context)
            }
        }
    )

    etat.erreur?.let { erreur ->
        Text(
            erreur,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error
        )
    }

    if (!etat.actif) {
        Text(
            "Consultez et modifiez vos notes depuis le navigateur d'un PC. Le serveur tourne sur " +
                "le téléphone : rien n'est installé sur le PC, et aucune note ne part vers " +
                "Internet. Le pont ne démarre jamais tout seul et se coupe après trente minutes " +
                "sans activité.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        return
    }

    // ---------------------------------------------------------------- adresses

    Text("Adresse à taper dans le navigateur", style = MaterialTheme.typography.bodyMedium)
    if (etat.adresses.isEmpty()) {
        Text(
            "Aucune adresse réseau : le téléphone n'est connecté à rien. Activez le Wi-Fi, ou " +
                "branchez le câble USB puis le partage de connexion.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.error
        )
    }
    etat.adresses.forEach { adresse ->
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(adresse.libelle, style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant)
                Text(
                    adresse.url,
                    style = MaterialTheme.typography.bodyLarge,
                    fontFamily = FontFamily.Monospace
                )
            }
            TextButton(onClick = { copier(context, adresse.url) }) { Text("Copier") }
        }
    }

    // ---------------------------------------------------------------- code

    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.weight(1f)) {
            Text("Code à saisir sur le PC", style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                etat.code.chunked(3).joinToString(" "),
                style = MaterialTheme.typography.headlineSmall,
                fontFamily = FontFamily.Monospace
            )
        }
        TextButton(onClick = { WebBridge.appairage.nouveauCode() }) { Text("Nouveau code") }
    }

    Text(
        when {
            WebBridge.appairage.sature() ->
                "Trop de codes erronés ont été essayés : l'appairage est bloqué. Touchez " +
                    "« Nouveau code » pour rouvrir."
            etat.clients > 0 -> "${etat.clients} navigateur(s) connecté(s)."
            else -> "Aucun navigateur connecté pour l'instant."
        },
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant
    )

    if (etat.clients > 0) {
        OutlinedButton(
            onClick = { WebBridge.appairage.toutRevoquer() },
            modifier = Modifier.fillMaxWidth()
        ) { Text("Déconnecter tous les navigateurs") }
    }

    // ---------------------------------------------------------------- réglages

    SwitchRowPont(
        label = "Autoriser la modification depuis le PC",
        checked = webEdit,
        onChange = { viewModel.setWebEdit(it) }
    )
    Text(
        if (webEdit) "Le PC peut écrire, créer et supprimer."
        else "Lecture seule : le PC affiche les notes sans pouvoir les changer.",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant
    )

    // Synchronisation avec 36Note pour Windows (D-004) : par défaut, seul le câble USB
    // (`adb forward`, connexion venue du téléphone lui-même) y a accès.
    SwitchRowPont(
        label = "Autoriser la synchronisation par le Wi-Fi ou le Bluetooth",
        checked = syncReseau,
        onChange = { actif -> if (actif) confirmerSyncReseau = true else viewModel.setSyncReseau(false) }
    )
    Text(
        if (syncReseau) "36Note pour Windows peut synchroniser toute la base par n'importe quelle liaison."
        else "La synchronisation avec 36Note pour Windows passe uniquement par le câble USB.",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant
    )
    if (confirmerSyncReseau) {
        AlertDialog(
            onDismissRequest = { confirmerSyncReseau = false },
            title = { Text("Synchroniser hors du câble USB ?") },
            text = {
                Text(
                    "La synchronisation transporte toute la base, et la liaison n'est pas " +
                        "chiffrée : sur un Wi-Fi partagé, une autre machine du réseau pourrait lire " +
                        "toutes les notes non protégées. Les éléments protégés, eux, voyagent " +
                        "toujours chiffrés. Le câble USB reste la liaison la plus sûre."
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    viewModel.setSyncReseau(true)
                    confirmerSyncReseau = false
                }) { Text("Autoriser") }
            },
            dismissButton = {
                TextButton(onClick = { confirmerSyncReseau = false }) { Text("Annuler") }
            }
        )
    }

    // ---------------------------------------------------------------- avertissements

    Text("Ce qu'il faut savoir", style = MaterialTheme.typography.bodyMedium)
    Text(
        "• La liaison n'est pas chiffrée. Sur un Wi-Fi partagé, une autre machine du réseau peut " +
            "lire ce qui circule. En câble USB ou en Bluetooth, la liaison est directe entre les " +
            "deux appareils : personne d'autre ne s'y trouve.\n\n" +
            "• Les notes protégées n'apparaissent sur le PC que si vous les avez déjà ouvertes " +
            "sur le téléphone. Le mot de passe ne traverse jamais le réseau, et le PC ne peut ni " +
            "le saisir, ni le changer.\n\n" +
            "• Tant que le pont est ouvert, quitter l'application ne reverrouille plus les " +
            "éléments protégés — sinon poser le téléphone couperait aussitôt le PC. Couper le " +
            "pont referme tout.\n\n" +
            "• Le pont s'éteint seul après trente minutes sans que personne ne s'en serve, même si " +
            "un onglet est resté ouvert, et les autorisations accordées aux navigateurs " +
            "disparaissent avec lui. Android 15 le limite aussi à six heures par jour.",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant
    )

    Text("Depuis un PC qui n'est pas sur le même Wi-Fi", style = MaterialTheme.typography.bodyMedium)
    Text(
        "Le pont écoute sur toutes les liaisons du téléphone, pas seulement le Wi-Fi. Deux façons " +
            "d'atteindre un PC d'entreprise :\n\n" +
            "1. Câble USB, puis Paramètres Android → Partage de connexion → Via USB. L'adresse " +
            "« Câble USB » apparaît alors ci-dessus. C'est la méthode la plus rapide et la plus " +
            "sûre.\n\n" +
            "2. Bluetooth : appairez les deux appareils, activez Partage de connexion → Via " +
            "Bluetooth, puis, sur le PC, rejoignez le réseau personnel du téléphone. L'adresse " +
            "« Bluetooth » apparaît ci-dessus. Le débit suffit largement à du texte.\n\n" +
            "Un navigateur ne sait pas parler Bluetooth directement : il lui faut une adresse IP, " +
            "et c'est précisément ce que fournit le partage de connexion. Certains PC d'entreprise " +
            "interdisent l'un comme l'autre — cela se règle dans leur politique, pas dans 36Note.",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant
    )

    Button(
        onClick = { WebBridgeService.arreter(context) },
        modifier = Modifier.fillMaxWidth()
    ) { Text("Couper l'accès maintenant") }
}

private fun copier(context: Context, texte: String) {
    val presse = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
    presse?.setPrimaryClip(ClipData.newPlainText("36Note", texte))
}

@Composable
private fun SwitchRowPont(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = null, modifier = Modifier.minimumInteractiveComponentSize())
    }
}
