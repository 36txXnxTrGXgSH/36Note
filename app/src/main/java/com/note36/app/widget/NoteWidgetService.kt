package com.note36.app.widget

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.widget.RemoteViews
import android.widget.RemoteViewsService
import com.note36.app.Note36App
import com.note36.app.R

/**
 * Alimente la liste défilante du widget.
 *
 * Le lanceur lie ce service, puis demande les lignes une à une. Tout se passe sur un fil de
 * liaison, jamais sur le fil principal : les méthodes ci-dessous doivent donc rester courtes et
 * ne rien attendre.
 */
class NoteWidgetService : RemoteViewsService() {
    override fun onGetViewFactory(intent: Intent): RemoteViewsFactory {
        val widgetId = intent.getIntExtra(
            AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID
        )
        return NoteWidgetFactory(applicationContext, widgetId)
    }
}

/**
 * Les lignes d'une note, telles que le bureau les affiche.
 *
 * ## Le contenu est relu à chaque rafraîchissement, jamais mis en cache ici
 * Le processus de 36Note peut avoir été tué entre deux regards sur le bureau ; le lanceur, lui,
 * garde le widget. `onDataSetChanged` relit donc le dépôt à chaque fois. C'est aussi ce qui rend
 * la mise à jour fidèle quand la note a changé depuis le pont web pendant que l'écran était
 * éteint.
 *
 * ## Et une note protégée ?
 * La même règle que partout ailleurs dans 36Note : **rien**. Pas une ligne, pas un aperçu. Après
 * un redémarrage du processus, aucune clé n'est en mémoire, donc tout ce qui est protégé est
 * verrouillé — le widget se referme de lui-même, sans qu'il y ait rien à programmer pour cela.
 */
class NoteWidgetFactory(
    private val context: android.content.Context,
    private val widgetId: Int
) : RemoteViewsService.RemoteViewsFactory {

    private var lignes: List<WidgetLine> = emptyList()
    private var noteId: String? = null

    override fun onCreate() = Unit

    override fun onDataSetChanged() {
        val app = context.applicationContext as Note36App
        noteId = WidgetPrefs.noteId(context, widgetId)
        val note = app.repository.find(noteId)
        lignes = when {
            note == null || !note.isNote -> emptyList()
            // `blocksOf` renvoie null quand la note est protégée et fermée : la liste reste vide
            // et c'est la vue « vide » qui explique pourquoi.
            else -> app.access.blocksOf(note)?.let { WidgetContent.lines(it) } ?: emptyList()
        }
    }

    override fun onDestroy() {
        lignes = emptyList()
    }

    override fun getCount(): Int = lignes.size

    override fun getViewAt(position: Int): RemoteViews {
        val vues = RemoteViews(context.packageName, R.layout.widget_ligne)
        val ligne = lignes.getOrNull(position) ?: return vues
        vues.setTextViewText(R.id.widget_ligne_texte, ligne.affiche.ifBlank { " " })

        // Ce que la ligne ajoute au gabarit posé par le provider : son identité, rien de plus.
        // Une ligne de tableau part sans identité de bloc — le gabarit ouvrira alors la note
        // dans l'application, seule capable d'éditer une cellule.
        val remplissage = Intent().apply {
            putExtra(NoteWidgetProvider.EXTRA_NOTE, noteId)
            if (ligne.editable) {
                putExtra(NoteWidgetProvider.EXTRA_BLOC, ligne.blockId)
                putExtra(NoteWidgetProvider.EXTRA_RANG, ligne.rang)
            }
        }
        vues.setOnClickFillInIntent(R.id.widget_ligne_texte, remplissage)
        return vues
    }

    override fun getLoadingView(): RemoteViews? = null

    override fun getViewTypeCount(): Int = 1

    /**
     * Identifiant stable d'une ligne.
     *
     * Renvoyer la position ferait clignoter toute la liste au moindre ajout. Le couple
     * (bloc, rang) est ce qui identifie réellement une ligne, ici comme dans les clics.
     */
    override fun getItemId(position: Int): Long {
        val ligne = lignes.getOrNull(position) ?: return position.toLong()
        return (ligne.blockId.hashCode().toLong() shl 16) xor ligne.rang.toLong()
    }

    override fun hasStableIds(): Boolean = true
}
