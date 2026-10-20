package com.note36.app.partage

import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.note36.app.MainActivity
import com.note36.app.R
import com.note36.app.data.Item

/**
 * Les notes où l'on partage le plus souvent, proposées **en tête** du menu de partage.
 *
 * ## Ce qu'une application peut faire, et ce qu'elle ne peut pas
 * Aucune application ne peut se placer d'office dans les favoris du menu de partage : ce rang
 * appartient à l'utilisateur, qui épingle une cible par un appui long, et au système, qui
 * classe les autres selon l'usage. Tenter de forcer ce classement n'est ni possible ni
 * souhaitable.
 *
 * Ce qu'Android permet en revanche, c'est de publier des **cibles de partage directes**
 * (« Sharing Shortcuts ») : la rangée du haut du menu, celle des conversations. Chaque note où
 * l'on a déjà partagé y devient une cible — « 36Note · Liens » — et un appui y dépose le contenu
 * directement, sans passer par le choix de la note.
 *
 * ## Jamais pour une note protégée
 * Le libellé d'une cible s'affiche dans le menu de partage de **toutes** les applications, donc
 * hors de 36Note : le titre « Codes bancaires » y serait lisible par quiconque tient le
 * téléphone. Une note protégée n'y apparaît pas, et en disparaît si elle le devient.
 *
 * Fonctionne à partir d'Android 10 ; sur les versions antérieures, les cibles ne s'affichent
 * simplement pas et le partage passe par le choix de la note.
 */
object RaccourcisPartage {

    private const val TAG = "36NotePartage"

    /** Doit être identique à la catégorie déclarée dans `res/xml/shortcuts.xml`. */
    const val CATEGORIE = "com.note36.app.category.AJOUTER_A_UNE_NOTE"

    private const val PREFIXE = "note_"

    fun identifiant(noteId: String) = PREFIXE + noteId

    fun noteDe(identifiantRaccourci: String?): String? =
        identifiantRaccourci?.takeIf { it.startsWith(PREFIXE) }?.removePrefix(PREFIXE)

    /**
     * Publie ou rafraîchit la cible d'une note.
     *
     * `pushDynamicShortcut` gère seul le plafond du système : au-delà, il retire la cible la moins
     * récemment utilisée. `reportShortcutUsed` fait remonter la note dans le classement — c'est
     * par l'usage, et seulement par lui, que 36Note gagne sa place.
     */
    fun publier(context: Context, note: Item) {
        if (note.isProtected || !note.isNote) {
            retirer(context, listOf(note.id))
            return
        }
        try {
            val titre = note.title.ifBlank { "Sans titre" }
            val raccourci = ShortcutInfoCompat.Builder(context, identifiant(note.id))
                .setShortLabel(titre.take(24))
                .setLongLabel("36Note · $titre".take(60))
                .setIcon(IconCompat.createWithResource(context, R.mipmap.ic_launcher))
                .setCategories(setOf(CATEGORIE))
                // « Longue durée » : c'est ce qui autorise le système à la proposer dans le menu
                // de partage, et à la garder d'une session à l'autre.
                .setLongLived(true)
                // Depuis le lanceur (appui long sur l'icône), la cible ouvre simplement la note.
                .setIntent(
                    Intent(context, MainActivity::class.java).apply {
                        action = MainActivity.ACTION_OUVRIR_NOTE
                        putExtra("note_id", note.id)
                    }
                )
                .build()
            ShortcutManagerCompat.pushDynamicShortcut(context, raccourci)
            ShortcutManagerCompat.reportShortcutUsed(context, identifiant(note.id))
        } catch (e: Exception) {
            // Un lanceur qui refuse les raccourcis ne doit pas faire échouer le partage lui-même.
            Log.w(TAG, "Cible de partage non publiée : ${e.javaClass.simpleName}")
        }
    }

    /** Retire les cibles de ces notes : supprimées, ou devenues protégées. */
    fun retirer(context: Context, noteIds: Collection<String>) {
        if (noteIds.isEmpty()) return
        val ids = noteIds.map { identifiant(it) }
        runCatching {
            ShortcutManagerCompat.removeDynamicShortcuts(context, ids)
            ShortcutManagerCompat.removeLongLivedShortcuts(context, ids)
        }
    }
}
