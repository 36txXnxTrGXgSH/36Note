package com.note36.app.ui.common

import androidx.fragment.app.FragmentActivity
import com.note36.app.data.Crypto
import com.note36.app.data.Item
import com.note36.app.ui.NotesViewModel
import com.note36.app.util.Biometrics

/** Ce que devient le contenu, une fois le mot de passe retiré : [dessus] est le dossier protégé qui le couvre encore. */
fun messageSansProtection(dessus: Item?): String =
    if (dessus == null) "Le contenu sera de nouveau enregistré en clair sur l'appareil."
    else "Le contenu restera protégé par le dossier « ${dessus.title.ifBlank { "Sans titre" }} » qui le contient."

/** Où retirer la protection d'un élément qui tient la sienne de [dossier]. */
fun messageProtegePar(dossier: Item): String =
    "Protégé par le dossier « ${dossier.title.ifBlank { "Sans titre" }} » : la protection se retire depuis ce dossier"

/** Enchaînements liés à la biométrie (activation puis déverrouillage). */
object LockFlow {

    /** Enveloppe la clé de l'élément avec la clé biométrique du Keystore. */
    fun enableBiometric(
        activity: FragmentActivity?,
        viewModel: NotesViewModel,
        itemId: String,
        itemName: String,
        onResult: (Boolean, String?) -> Unit
    ) {
        if (activity == null) {
            onResult(false, "Activité indisponible")
            return
        }
        val rawKey = viewModel.rawKeyOf(itemId)
        if (rawKey == null) {
            onResult(false, "Élément verrouillé")
            return
        }
        val cipher = runCatching { Crypto.biometricEncryptCipher() }.getOrElse {
            onResult(false, "Biométrie indisponible sur cet appareil")
            return
        }
        Biometrics.authenticate(
            activity = activity,
            title = "Activer la biométrie",
            subtitle = itemName,
            cipher = cipher,
            onSuccess = { authenticated ->
                val payload = runCatching { Crypto.wrapWithBiometricCipher(authenticated, rawKey) }.getOrNull()
                if (payload == null) onResult(false, "Enregistrement impossible")
                else {
                    viewModel.saveBiometricPayload(itemId, payload)
                    onResult(true, null)
                }
            },
            onError = { message -> onResult(false, message) }
        )
    }

    /** Déverrouille un élément grâce à l'empreinte / au visage. */
    fun unlockWithBiometric(
        activity: FragmentActivity?,
        viewModel: NotesViewModel,
        itemId: String,
        itemName: String,
        onResult: (Boolean, String?) -> Unit
    ) {
        if (activity == null) {
            onResult(false, "Activité indisponible")
            return
        }
        val payload = viewModel.biometricPayload(itemId)
        if (payload == null) {
            onResult(false, "Biométrie non configurée")
            return
        }
        val cipher = runCatching { Crypto.biometricDecryptCipher(payload) }.getOrElse {
            viewModel.clearBiometricPayload(itemId)
            onResult(false, "Clé biométrique invalidée, utilisez le mot de passe")
            return
        }
        Biometrics.authenticate(
            activity = activity,
            title = "Déverrouiller",
            subtitle = itemName,
            cipher = cipher,
            onSuccess = { authenticated ->
                val bytes = runCatching { Crypto.unwrapWithBiometricCipher(authenticated, payload) }.getOrNull()
                if (bytes != null && viewModel.unlockWithKeyBytes(itemId, bytes)) onResult(true, null)
                else {
                    // Clé recréée depuis (empreinte ajoutée), ou mot de passe changé ailleurs : cette
                    // enveloppe n'ouvrira plus jamais rien, et l'empreinte serait redemandée sans fin.
                    viewModel.clearBiometricPayload(itemId)
                    onResult(false, "L'empreinte n'ouvre plus cet élément : utilisez le mot de passe")
                }
            },
            onError = { message -> onResult(false, message) }
        )
    }
}
