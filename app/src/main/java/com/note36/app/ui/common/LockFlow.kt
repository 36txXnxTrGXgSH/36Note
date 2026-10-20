package com.note36.app.ui.common

import androidx.fragment.app.FragmentActivity
import com.note36.app.data.Crypto
import com.note36.app.ui.NotesViewModel
import com.note36.app.util.Biometrics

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
                if (bytes == null) onResult(false, "Déchiffrement impossible")
                else if (viewModel.unlockWithKeyBytes(itemId, bytes)) onResult(true, null)
                else onResult(false, "Clé invalide")
            },
            onError = { message -> onResult(false, message) }
        )
    }
}
