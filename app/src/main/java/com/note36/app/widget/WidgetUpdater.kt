package com.note36.app.widget

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.util.Log
import com.note36.app.R

/**
 * Prévient les widgets qu'il faut se redessiner.
 *
 * ## Ce qui fait le « temps réel »
 * Toute modification d'une note passe par `NotesRepository`, et son flux `items` est observé une
 * fois pour toutes par `Note36App`. Le widget se met donc à jour qu'on ait écrit depuis
 * l'éditeur du téléphone, depuis la fenêtre d'édition rapide du bureau, ou depuis le navigateur
 * d'un PC par le pont web — sans que chacun de ces trois chemins ait à y penser.
 *
 * ## Deux appels, et pas un seul
 * `notifyAppWidgetViewDataChanged` demande à la liste de recharger ses lignes ; il ne redessine
 * pas ce qui l'entoure. `updateAppWidget` refait l'en-tête (le titre a pu changer, la note a pu
 * être verrouillée). Ne faire que le premier laisse un titre périmé au-dessus d'un contenu à
 * jour, ce qui est pire que les deux périmés ensemble.
 */
object WidgetUpdater {

    private const val TAG = "36NoteWidget"

    fun rafraichir(context: Context) {
        val app = context.applicationContext
        try {
            val manager = AppWidgetManager.getInstance(app) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(app, NoteWidgetProvider::class.java))
            if (ids.isEmpty()) return
            manager.notifyAppWidgetViewDataChanged(ids, R.id.widget_liste)
            NoteWidgetProvider.redessiner(app, manager, ids)
        } catch (e: Exception) {
            // Un lanceur absent ou en cours de remplacement fait échouer l'appel : le widget se
            // remettra à jour tout seul au prochain dessin. Rien ne justifie de faire tomber
            // l'écriture d'une note pour cela.
            Log.w(TAG, "rafraîchissement impossible : ${e.javaClass.simpleName}")
        }
    }
}
