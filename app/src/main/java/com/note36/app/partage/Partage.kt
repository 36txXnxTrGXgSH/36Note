package com.note36.app.partage

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageRef
import com.note36.app.data.debut

/**
 * Ce qu'on reçoit d'une autre application, posé à la suite d'une note.
 *
 * Tout est pur : aucune dépendance au réseau ni à Android. La récupération des aperçus vit dans
 * [ApercuLien], l'écran dans [PartageActivity] ; ici, seulement les décisions — ce qui rend
 * celles-ci vérifiables une à une.
 */
object Partage {

    private val URL = Regex("""https?://[^\s<>"']+""", RegexOption.IGNORE_CASE)

    /** Première adresse web du texte, ponctuation finale retirée. */
    fun premiereUrl(texte: String?): String? {
        val brute = texte?.let { URL.find(it)?.value } ?: return null
        // « voir https://exemple.fr/page. » : le point final n'appartient pas à l'adresse.
        return brute.trimEnd('.', ',', ';', ':', '!', '?', ')', ']', '»')
    }

    /**
     * Ce que le partage apporte : un titre proposé pour une note neuve, et le texte **tel quel**.
     *
     * Tel quel, et en un seul morceau : c'est ce qui a été demandé — tout ce qu'on importe
     * atterrit dans un même paragraphe. Passer le texte par l'analyseur Markdown l'aurait
     * découpé en blocs, aurait pris sa première ligne pour un titre, et un « # » en début de
     * ligne — banal dans un tweet — pour un intertitre.
     */
    data class Contenu(val titre: String?, val texte: String)

    fun contenuDuTexte(texte: String?, sujet: String?): Contenu {
        val propre = texte?.removePrefix("\uFEFF")?.trim().orEmpty()
        val sujetPropre = sujet?.trim()?.takeIf { it.isNotBlank() }
        // Titre d'une éventuelle note neuve : le sujet transmis, sinon la première ligne qui
        // n'est pas l'adresse, sinon le nom du site.
        val titre = sujetPropre
            ?: propre.lines().map { it.trim() }
                .firstOrNull { it.isNotBlank() && premiereUrl(it) != it }
                ?.debut(120)
            ?: premiereUrl(propre)?.let { hote(it) }
        return Contenu(titre, propre)
    }

    /**
     * Le texte à poser, en **un seul paragraphe** : le texte partagé, puis la source si le
     * texte ne la contenait pas déjà.
     *
     * ⚠️ Aucun titre n'est ajouté. La 1.7 reprenait le titre de la page (« Untel (@compte) on
     * X ») au-dessus du lien : il se lisait comme une légende, qui a été explicitement refusée.
     * Le titre ne sert plus qu'à nommer une note neuve.
     */
    fun texteAPoser(contenu: Contenu, url: String?): String {
        val lignes = mutableListOf<String>()
        if (contenu.texte.isNotBlank()) lignes += contenu.texte
        if (url != null && !contenu.texte.contains(url)) lignes += "Source : $url"
        return lignes.joinToString("\n")
    }

    /**
     * Pose le partage **à la suite** d'une note, sans rien remplacer.
     *
     * - Sans aperçu, le texte rejoint le **dernier paragraphe** de la note s'il la termine : les
     *   partages successifs s'accumulent dans un même paragraphe, une ligne chacun. Les mises
     *   en forme de ce paragraphe restent valables, puisqu'on n'écrit qu'après elles.
     * - Avec une image, elle ne peut pas entrer dans un paragraphe : elle vient en bloc Image,
     *   **sans légende** (demandé : la légende répétait le titre déjà présent dans le texte),
     *   suivie d'un paragraphe pour le texte.
     * - Une note qui ne contient qu'un paragraphe vide (tout juste créée) est simplement
     *   remplie, sans laisser de ligne blanche en tête.
     */
    fun poser(existants: List<Block>, image: ImageRef?, texte: String): List<Block> {
        val seulementVide = existants.size == 1 &&
            existants.first().type == BlockType.TEXT &&
            existants.first().text.isBlank()
        val base = if (seulementVide) emptyList() else existants
        val derniere = base.lastOrNull()

        if (image == null && texte.isNotBlank() && derniere?.type == BlockType.TEXT) {
            val separateur = if (derniere.text.isEmpty() || derniere.text.endsWith("\n")) "" else "\n"
            return base.dropLast(1) + derniere.copy(text = derniere.text + separateur + texte)
        }

        val nouveaux = listOfNotNull(
            image?.let { Block(type = BlockType.IMAGE, image = it) },
            texte.takeIf { it.isNotBlank() }?.let { Block(type = BlockType.TEXT, text = it) }
        )
        return if (nouveaux.isEmpty()) existants else base + nouveaux
    }

    /** Nom d'hôte sans « www. », pour titrer une note quand rien d'autre ne le fait. */
    fun hote(url: String): String? = runCatching {
        java.net.URI(url).host?.removePrefix("www.")
    }.getOrNull()
}
