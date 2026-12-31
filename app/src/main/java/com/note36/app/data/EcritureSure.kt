package com.note36.app.data

import java.io.File
import java.io.FileOutputStream

/**
 * Écrit [texte] et attend qu'il soit **sur le support**, pas seulement dans la mémoire du système.
 *
 * Sans cette attente, une batterie qui lâche juste après un enregistrement peut laisser un fichier
 * au bon nom, mais vide : le renommage est arrivé sur le support avant le contenu.
 */
internal fun File.ecrireSurLeSupport(texte: String) {
    FileOutputStream(this).use {
        it.write(texte.toByteArray())
        it.fd.sync()
    }
}
