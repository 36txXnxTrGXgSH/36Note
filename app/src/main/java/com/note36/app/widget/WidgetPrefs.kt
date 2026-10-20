package com.note36.app.widget

import android.appwidget.AppWidgetManager
import android.content.Context

/**
 * Quelle note affiche chaque widget posé sur le bureau.
 *
 * Un fichier de préférences à part, et non celui des réglages de l'application : ces entrées sont
 * indexées par l'identifiant que le lanceur attribue au widget, elles n'ont aucun sens ailleurs,
 * et les mélanger rendrait leur ménage impossible à faire proprement.
 *
 * ## Le ménage, justement
 * Android prévient de la suppression d'un widget par `onDeleted`, mais **ce rappel n'arrive pas
 * toujours** : un lanceur remplacé, une restauration de sauvegarde, un plantage, et l'entrée
 * reste. `nettoyer` retire donc au démarrage tout ce qui ne correspond plus à un widget vivant —
 * sans quoi le fichier grossit indéfiniment avec des identifiants morts.
 */
object WidgetPrefs {

    private const val FICHIER = "36note_widgets"
    private const val PREFIXE_NOTE = "note_"

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(FICHIER, Context.MODE_PRIVATE)

    fun noteId(context: Context, widgetId: Int): String? =
        prefs(context).getString(PREFIXE_NOTE + widgetId, null)

    fun setNoteId(context: Context, widgetId: Int, noteId: String) {
        prefs(context).edit().putString(PREFIXE_NOTE + widgetId, noteId).apply()
    }

    fun oublier(context: Context, widgetIds: IntArray) {
        val edition = prefs(context).edit()
        widgetIds.forEach { edition.remove(PREFIXE_NOTE + it) }
        edition.apply()
    }

    /**
     * Identifiants de tous les widgets 36Note actuellement posés sur un bureau.
     *
     * ⚠️ Renvoie `null` quand la question n'a pas pu être posée, et un tableau **vide** quand la
     * réponse est « aucun ». Confondre les deux serait grave : [nettoyer] efface les entrées qui
     * ne correspondent à aucun widget vivant, donc un échec d'interrogation traduit en « aucun »
     * effacerait la configuration de **tous** les widgets d'un coup, et chacun afficherait
     * ensuite « note introuvable » sans que rien n'explique pourquoi.
     */
    fun widgetsVivants(context: Context): IntArray? = try {
        AppWidgetManager.getInstance(context).getAppWidgetIds(
            android.content.ComponentName(context, NoteWidgetProvider::class.java)
        )
    } catch (e: Exception) {
        null
    }

    /** Retire les entrées dont le widget n'existe plus. Sans effet si l'on ne peut pas savoir. */
    fun nettoyer(context: Context) {
        val vivants = (widgetsVivants(context) ?: return).toSet()
        val edition = prefs(context).edit()
        var change = false
        prefs(context).all.keys
            .filter { it.startsWith(PREFIXE_NOTE) }
            .forEach { cle ->
                val id = cle.removePrefix(PREFIXE_NOTE).toIntOrNull()
                if (id == null || id !in vivants) {
                    edition.remove(cle)
                    change = true
                }
            }
        if (change) edition.apply()
    }
}
