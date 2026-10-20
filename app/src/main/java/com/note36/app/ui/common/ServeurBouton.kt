package com.note36.app.ui.common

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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CloudDone
import androidx.compose.material.icons.filled.CloudOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.note36.app.web.EtatPont
import com.note36.app.web.WebBridge
import com.note36.app.web.WebBridgeService
import kotlinx.coroutines.delay

/**
 * Interrupteur du pont web, dans la barre du haut.
 *
 * Les réglages portent déjà la version complète, avec ses explications. Celui-ci répond à un
 * autre besoin : allumer ou couper l'accès **sans quitter l'écran où l'on se trouve**, et voir
 * d'un coup d'œil s'il est ouvert — un serveur qu'on oublie allumé est précisément ce qu'un
 * interrupteur enfoui dans les réglages produit.
 *
 * L'icône ne se contente pas de changer de forme : elle passe à la couleur d'accent quand le
 * pont tourne. Une différence de forme seule se remarque mal dans une barre de six boutons.
 */
@Composable
fun ServeurBouton() {
    val context = LocalContext.current
    val etat by WebBridge.etat.collectAsState()
    var fiche by remember { mutableStateOf(false) }

    val permission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {
        // Un refus n'empêche pas le pont de fonctionner, il le rend seulement moins visible :
        // on démarre dans les deux cas.
        WebBridgeService.demarrer(context)
        fiche = true
    }

    IconButton(
        onClick = {
            when {
                etat.actif -> fiche = true
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
                    permission.launch(Manifest.permission.POST_NOTIFICATIONS)

                else -> {
                    WebBridgeService.demarrer(context)
                    fiche = true
                }
            }
        }
    ) {
        Icon(
            if (etat.actif) Icons.Default.CloudDone else Icons.Default.CloudOff,
            contentDescription = if (etat.actif) "Serveur 36Note ouvert" else "Serveur 36Note fermé",
            tint = if (etat.actif) MaterialTheme.colorScheme.primary
            else MaterialTheme.colorScheme.onSurface
        )
    }

    if (fiche) {
        FicheServeur(
            etat = etat,
            onCopier = { copier(context, it) },
            onCouper = {
                WebBridgeService.arreter(context)
                fiche = false
            },
            onFermer = { fiche = false }
        )
    }
}

/**
 * Ce qu'il faut taper sur le PC : l'adresse et le code.
 *
 * Le service ne republie son état que toutes les trente secondes. Tant que cette fiche est
 * ouverte on rafraîchit plus souvent, sinon l'adresse resterait vide pendant une demi-minute
 * après l'allumage — le temps que l'utilisateur conclut que ça ne marche pas.
 */
@Composable
private fun FicheServeur(
    etat: EtatPont,
    onCopier: (String) -> Unit,
    onCouper: () -> Unit,
    onFermer: () -> Unit
) {
    val context = LocalContext.current
    LaunchedEffect(etat.actif) {
        while (etat.actif) {
            delay(1_500)
            WebBridge.publier(context, erreur = null)
        }
    }

    AlertDialog(
        onDismissRequest = onFermer,
        title = { Text(if (etat.actif) "Serveur 36Note ouvert" else "Serveur 36Note") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                etat.erreur?.let {
                    Text(it, style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error)
                }

                if (etat.adresses.isEmpty()) {
                    Text(
                        "Aucune adresse réseau : le téléphone n'est connecté à rien. Activez le " +
                            "Wi-Fi, ou branchez le câble USB puis le partage de connexion.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }

                etat.adresses.forEach { adresse ->
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                adresse.libelle,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                            Text(
                                adresse.url,
                                style = MaterialTheme.typography.bodyLarge,
                                fontFamily = FontFamily.Monospace
                            )
                        }
                        TextButton(onClick = { onCopier(adresse.url) }) { Text("Copier") }
                    }
                }

                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "Code à saisir sur le PC",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        Text(
                            etat.code.chunked(3).joinToString(" "),
                            style = MaterialTheme.typography.headlineSmall,
                            fontFamily = FontFamily.Monospace
                        )
                    }
                    TextButton(onClick = { WebBridge.appairage.nouveauCode() }) { Text("Nouveau") }
                }

                Text(
                    when {
                        WebBridge.appairage.sature() ->
                            "Trop de codes erronés : touchez « Nouveau » pour rouvrir l'appairage."
                        etat.clients > 0 -> "${etat.clients} navigateur(s) connecté(s)."
                        else -> "Aucun navigateur connecté."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )

                Text(
                    "La liaison n'est pas chiffrée : sur un Wi-Fi partagé, une autre machine du " +
                        "réseau peut lire ce qui circule. Le pont se coupe seul après trente " +
                        "minutes sans activité. Réglages → Consulter depuis un PC pour le détail.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        },
        confirmButton = { TextButton(onClick = onCouper) { Text("Couper l'accès") } },
        dismissButton = { TextButton(onClick = onFermer) { Text("Fermer") } }
    )
}

private fun copier(context: Context, texte: String) {
    val presse = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
    presse?.setPrimaryClip(ClipData.newPlainText("36Note", texte))
}
