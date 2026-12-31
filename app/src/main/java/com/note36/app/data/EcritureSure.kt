package com.note36.app.data

import java.io.File
import java.io.FileOutputStream
import java.io.OutputStream

/**
 * Écrit [texte] et attend qu'il soit **sur le support**, pas seulement dans la mémoire du système.
 *
 * Sans cette attente, une batterie qui lâche juste après un enregistrement peut laisser un fichier
 * au bon nom, mais vide : le renommage est arrivé sur le support avant le contenu.
 */
internal fun File.ecrireSurLeSupport(texte: String) = ecrireSurLeSupport { it.write(texte.toByteArray()) }

/** Comme ci-dessus, au fil de l'eau : [ecrire] n'a pas à tenir tout le contenu en mémoire. */
internal fun File.ecrireSurLeSupport(ecrire: (OutputStream) -> Unit) {
    FileOutputStream(this).use {
        ecrire(it)
        it.fd.sync()
    }
}
