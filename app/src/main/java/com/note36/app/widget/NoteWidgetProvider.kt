package com.note36.app.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.RemoteViews
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.R
import androidx.compose.ui.graphics.toArgb
import com.note36.app.ui.theme.Palette

/**
 * Le widget « une note sur le bureau ».
 *
 * ## Ce qu'un widget Android sait faire, et ce qu'il ne sait pas
 * Un widget est dessiné par le processus du **lanceur**, à partir d'un `RemoteViews` que nous lui
 * envoyons. Cela impose deux limites qui décident de toute l'architecture de ce dossier :
 *
 * 1. **Aucun champ de saisie.** `RemoteViews` n'accepte qu'une liste fermée de vues, et `EditText`
 *    n'en fait pas partie — ce n'est pas contournable. On ne tape donc jamais *dans* le widget :
 *    toucher une ligne ouvre [QuickEditActivity], une fenêtre transparente posée par-dessus le
 *    bureau, qui reste visible derrière. C'est ce qui s'en approche le plus.
 * 2. **Aucun accès à notre thème.** Les couleurs viennent de `values/widget_colors.xml`, avec un
 *    jeu sombre dans `values-night` : le lanceur applique le mode clair ou sombre du système.
 *
 * ## Un seul clic possible par ligne
 * Les vues d'une collection ne portent pas de `PendingIntent` propre — ce serait un objet système
 * par ligne. On pose un **gabarit** sur la liste (`setPendingIntentTemplate`) et chaque ligne n'y
 * ajoute que ses données (`setOnClickFillInIntent`). D'où l'identité (bloc, rang) transportée
 * dans l'intention de remplissage.
 */
class NoteWidgetProvider : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, widgetIds: IntArray) {
        redessiner(context, manager, widgetIds)
        /*
         * Le ménage a lieu **ici**, et non au démarrage de l'application.
         *
         * Deux raisons. D'abord la justesse : à cet instant le système vient de nous donner la
         * liste des widgets vivants, elle est donc fiable — au lancement du processus, rien ne
         * garantit qu'elle le soit. Ensuite l'absence de course : lancé en tâche de fond au
         * démarrage, le ménage pouvait effacer une configuration à l'instant même où on
         * l'écrivait.
         */
        WidgetPrefs.nettoyer(context)
    }

    override fun onDeleted(context: Context, widgetIds: IntArray) {
        WidgetPrefs.oublier(context, widgetIds)
    }

    /**
     * Le widget a été étiré ou rétréci.
     *
     * On redessine : la liste ne se réadapte pas d'elle-même, et l'en-tête doit pouvoir masquer
     * ses boutons quand la largeur ne les porte plus.
     */
    override fun onAppWidgetOptionsChanged(
        context: Context,
        manager: AppWidgetManager,
        widgetId: Int,
        options: android.os.Bundle?
    ) {
        redessiner(context, manager, intArrayOf(widgetId))
    }

    companion object {

        /** Action interne : ouvrir la fenêtre d'édition rapide sur une ligne. */
        const val ACTION_EDITER = "com.note36.app.widget.EDITER"

        const val EXTRA_NOTE = "note_id"
        const val EXTRA_BLOC = "bloc_id"
        const val EXTRA_RANG = "rang"
        const val EXTRA_AJOUT = "ajout"

        fun redessiner(context: Context, manager: AppWidgetManager, widgetIds: IntArray) {
            widgetIds.forEach { widgetId ->
                runCatching { manager.updateAppWidget(widgetId, construire(context, widgetId)) }
            }
        }

        internal fun construire(context: Context, widgetId: Int): RemoteViews {
            val vues = RemoteViews(context.packageName, R.layout.widget_note)
            val app = context.applicationContext as Note36App
            val noteId = WidgetPrefs.noteId(context, widgetId)
            val note = app.repository.find(noteId)

            // ---------------------------------------------------------------- en-tête
            if (note == null) {
                vues.setTextViewText(R.id.widget_titre, context.getString(R.string.app_name))
                vues.setInt(R.id.widget_couleur, "setBackgroundColor", Palette.accent(0).toArgb())
            } else {
                vues.setTextViewText(R.id.widget_titre, note.title.ifBlank { "Sans titre" })
                vues.setInt(
                    R.id.widget_couleur,
                    "setBackgroundColor",
                    Palette.accent(note.colorIndex).toArgb()
                )
            }

            val verrouillee = note != null && app.access.isLocked(note)

            // Le bouton « + » n'a pas de sens sur une note qu'on n'a pas le droit de lire :
            // il écrirait à l'aveugle dans un contenu chiffré.
            vues.setViewVisibility(
                R.id.widget_ajouter,
                if (note == null || verrouillee) android.view.View.GONE else android.view.View.VISIBLE
            )

            // ---------------------------------------------------------------- la liste
            val service = Intent(context, NoteWidgetService::class.java).apply {
                putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId)
                // ⚠️ Sans données uniques, Android considère deux intentions de service comme
                // identiques dès que leurs extras se ressemblent : deux widgets posant deux notes
                // différentes se retrouveraient alors à afficher la même. L'URI porte donc
                // l'identifiant du widget.
                data = Uri.parse("36note://widget/$widgetId")
            }
            vues.setRemoteAdapter(R.id.widget_liste, service)
            vues.setEmptyView(R.id.widget_liste, R.id.widget_vide)
            vues.setTextViewText(
                R.id.widget_vide,
                when {
                    note == null -> context.getString(R.string.widget_note_absente)
                    verrouillee -> context.getString(R.string.widget_protege)
                    else -> context.getString(R.string.widget_note_vide)
                }
            )

            // ---------------------------------------------------------------- les clics
            // L'en-tête ouvre l'application sur la note : c'est la porte vers tout ce que le
            // widget ne sait pas faire (tableaux, mise en forme, déverrouillage).
            vues.setOnClickPendingIntent(R.id.widget_ouvrir, ouvrirApplication(context, widgetId, noteId))
            vues.setOnClickPendingIntent(R.id.widget_titre, ouvrirApplication(context, widgetId, noteId))
            vues.setOnClickPendingIntent(R.id.widget_vide, ouvrirApplication(context, widgetId, noteId))

            if (note != null && !verrouillee) {
                vues.setOnClickPendingIntent(R.id.widget_ajouter, ajouterLigne(context, widgetId, note.id))
                vues.setPendingIntentTemplate(R.id.widget_liste, gabaritEdition(context, widgetId))
            }
            return vues
        }

        /**
         * Ouvre 36Note sur la note du widget.
         *
         * `FLAG_ACTIVITY_CLEAR_TOP` plutôt qu'une nouvelle tâche : l'application est en
         * `singleTop`, et sans cela une note déjà ouverte resterait affichée à la place de celle
         * que l'on vient de toucher sur le bureau.
         */
        private fun ouvrirApplication(context: Context, widgetId: Int, noteId: String?): PendingIntent {
            val intention = Intent(context, MainActivity::class.java).apply {
                action = MainActivity.ACTION_OUVRIR_NOTE
                putExtra(EXTRA_NOTE, noteId)
                addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                data = Uri.parse("36note://ouvrir/$widgetId")
            }
            return PendingIntent.getActivity(
                context, widgetId, intention,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
        }

        private fun ajouterLigne(context: Context, widgetId: Int, noteId: String): PendingIntent {
            val intention = Intent(context, QuickEditActivity::class.java).apply {
                action = ACTION_EDITER
                putExtra(EXTRA_NOTE, noteId)
                putExtra(EXTRA_AJOUT, true)
                data = Uri.parse("36note://ajouter/$widgetId")
            }
            return PendingIntent.getActivity(
                context, widgetId, intention,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
        }

        /**
         * Gabarit de clic des lignes.
         *
         * **`FLAG_MUTABLE` est obligatoire ici**, et c'est la seule intention du fichier qui le
         * soit : un gabarit sert précisément à être complété par les données de la ligne touchée
         * (`setOnClickFillInIntent`). Le déclarer immuable donne un widget dont les lignes ne
         * réagissent pas — sans le moindre message d'erreur.
         */
        private fun gabaritEdition(context: Context, widgetId: Int): PendingIntent {
            val intention = Intent(context, QuickEditActivity::class.java).apply {
                action = ACTION_EDITER
                data = Uri.parse("36note://editer/$widgetId")
            }
            return PendingIntent.getActivity(
                context, widgetId, intention,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
            )
        }

        /** Redessine tous les widgets 36Note du bureau. */
        fun tous(context: Context) {
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(context, NoteWidgetProvider::class.java))
            redessiner(context, manager, ids)
        }
    }
}
