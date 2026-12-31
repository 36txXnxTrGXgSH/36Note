package com.note36.app.data

import android.os.Build
import android.system.Os
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Empêche Android 8 d'effacer les notes en croyant vider le cache.
 *
 * Android 8.0 et 8.1 reconnaissent les dossiers `cache` et `code_cache` d'une application à leur
 * numéro d'emplacement (inode), noté sur le dossier de l'application. « Effacer les données »
 * supprime ces dossiers sans effacer le numéro noté. Un dossier créé ensuite peut le recevoir, et
 * c'est parfois `files`, qui contient les notes : la mise à jour suivante de l'application le vide.
 * Constaté le 28/12/2026 ; Android 9 et plus effacent le numéro avec les données.
 *
 * Sans numéro noté, Android revient au nom du dossier, toujours juste.
 */
object ReperesDuCache {

    /** Dossiers dont Android note le numéro. */
    private val VIDES = listOf("cache", "code_cache")

    fun attribut(nom: String) = "user.inode_$nom"

    /**
     * Oublie les numéros qui ne désignent plus le bon dossier. À appeler à chaque démarrage :
     * « Effacer les données » ferme l'application, un numéro périmé est donc vu avant de servir.
     */
    fun oublierLesPerimes(dossierDonnees: File) {
        if (Build.VERSION.SDK_INT > Build.VERSION_CODES.O_MR1) return
        for (nom in VIDES) runCatching {
            val note = numero(Os.getxattr(dossierDonnees.path, attribut(nom)))
            val reel = runCatching { Os.stat(File(dossierDonnees, nom).path).st_ino }.getOrNull()
            if (note != reel) Os.removexattr(dossierDonnees.path, attribut(nom))
        }
    }

    /** Android l'écrit sur 8 octets, ou 4 quand il est en 32 bits. */
    private fun numero(octets: ByteArray): Long {
        val tampon = ByteBuffer.wrap(octets).order(ByteOrder.nativeOrder())
        return if (octets.size >= Long.SIZE_BYTES) tampon.long else tampon.int.toLong() and 0xFFFFFFFFL
    }
}
