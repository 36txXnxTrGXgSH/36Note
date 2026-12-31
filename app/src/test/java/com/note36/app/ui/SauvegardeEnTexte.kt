package com.note36.app.ui

import com.note36.app.data.Item
import java.io.ByteArrayOutputStream
import java.io.OutputStream

private fun texte(ecrire: (OutputStream) -> Unit) = ByteArrayOutputStream().also(ecrire).toString("UTF-8")

/** La sauvegarde complète telle que l'application l'écrit, en un texte. */
fun NotesViewModel.exportedBackup(): String = texte { ecrireSauvegarde(it) }

/** Le `.36note` d'un seul élément. */
fun NotesViewModel.exportedDocument(item: Item): String = texte { ecrireDocument(it, item) }
