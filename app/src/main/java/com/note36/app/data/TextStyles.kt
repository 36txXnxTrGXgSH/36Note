package com.note36.app.data

/**
 * Manipulation des mises en forme appliquées à des portions de texte.
 *
 * Les intervalles doivent suivre le texte quand celui-ci est modifié : sans cela, une couleur
 * appliquée à un mot glisserait sur le mot voisin dès la première frappe.
 */
object TextStyles {

    /** Applique un style à l'intervalle [start, end), en découpant les styles existants. */
    fun apply(
        spans: List<StyleSpan>,
        start: Int,
        end: Int,
        colorIndex: Int?,
        sizeStep: Int?,
        resetColor: Boolean = false,
        /** Attribut à poser (`true`) ou à retirer (`false`) ; `null` : on ne touche à aucun. */
        attribut: Attribut? = null,
        valeur: Boolean = true,
        /** Surligneur à poser (`null` : inchangé). */
        surligneur: Int? = null,
        retirerSurligneur: Boolean = false,
        /** Taille en points à poser ; 0 la retire ; `null` : inchangée. */
        taillePt: Int? = null
    ): List<StyleSpan> {
        if (end <= start) return spans

        val result = mutableListOf<StyleSpan>()

        // Ce qui dépasse de la sélection est conservé tel quel
        spans.forEach { span ->
            when {
                span.end <= start || span.start >= end -> result += span
                else -> {
                    if (span.start < start) result += span.copy(end = start)
                    if (span.end > end) result += span.copy(start = end)
                }
            }
        }

        // La sélection est découpée aux frontières des styles existants : chaque morceau
        // conserve ainsi ses propres attributs quand on ne change que la couleur ou la taille.
        val points = (listOf(start, end) + spans.flatMap { listOf(it.start, it.end) })
            .filter { it in start..end }
            .distinct()
            .sorted()

        points.zipWithNext().forEach { (from, to) ->
            if (to > from) {
                val existing = spans.firstOrNull { it.start <= from && it.end >= to }
                val piece = StyleSpan(
                    start = from,
                    end = to,
                    colorIndex = when {
                        resetColor -> null
                        colorIndex != null -> colorIndex
                        else -> existing?.colorIndex
                    },
                    // Une taille en points et un cran de taille ne se cumulent pas : poser l'un retire l'autre.
                    sizeStep = when {
                        taillePt != null -> 0
                        else -> sizeStep ?: existing?.sizeStep ?: 0
                    },
                    taillePt = when {
                        taillePt != null -> taillePt.takeIf { it > 0 }
                        sizeStep != null -> null
                        else -> existing?.taillePt
                    },
                    bold = if (attribut == Attribut.GRAS) valeur else existing?.bold ?: false,
                    italic = if (attribut == Attribut.ITALIQUE) valeur else existing?.italic ?: false,
                    underline = if (attribut == Attribut.SOULIGNE) valeur else existing?.underline ?: false,
                    strike = if (attribut == Attribut.BARRE) valeur else existing?.strike ?: false,
                    // Menu « Styles » (1.27, D-061) : mêmes règles que le gras.
                    code = if (attribut == Attribut.CODE) valeur else existing?.code ?: false,
                    mono = if (attribut == Attribut.MONO) valeur else existing?.mono ?: false,
                    majuscules = if (attribut == Attribut.MAJUSCULES) valeur else existing?.majuscules ?: false,
                    position = when {
                        attribut == Attribut.EXPOSANT -> if (valeur) 1 else 0
                        attribut == Attribut.INDICE -> if (valeur) -1 else 0
                        else -> existing?.position ?: 0
                    },
                    highlight = when {
                        retirerSurligneur -> null
                        surligneur != null -> surligneur
                        else -> existing?.highlight
                    },
                    // Les champs d'une version plus récente suivent le morceau (D-040) : poser le
                    // gras sur une portion qui les porte ne doit pas les effacer.
                    inconnus = existing?.inconnus ?: AUCUN_INCONNU
                )
                if (!piece.isEmpty) result += piece
            }
        }

        return normalize(result)
    }

    /**
     * Tout l'intervalle [start, end) porte-t-il déjà cet attribut ?
     *
     * C'est la règle des traitements de texte : le bouton « Gras » met en gras une sélection qui
     * ne l'est pas, **ou seulement en partie**, et retire le gras d'une sélection entièrement en
     * gras. Un intervalle vide ne porte rien.
     */
    fun entierementEn(spans: List<StyleSpan>, start: Int, end: Int, attribut: Attribut): Boolean =
        couvert(spans, start, end) { it.a(attribut) }

    /**
     * Chaque caractère de [start, end) est-il couvert par une portion qui répond à [critere] ?
     * Faux pour un intervalle vide. Sert aussi au menu « Styles » (surligneur jaune, « Petit »),
     * qui n'est pas un simple attribut.
     */
    fun couvert(spans: List<StyleSpan>, start: Int, end: Int, critere: (StyleSpan) -> Boolean): Boolean {
        if (end <= start) return false
        var position = start
        spans.filter { critere(it) && it.end > start && it.start < end }
            .sortedBy { it.start }
            .forEach { span ->
                if (span.start > position) return false
                position = maxOf(position, span.end)
            }
        return position >= end
    }

    /** Active ou désactive un attribut sur l'intervalle, selon qu'il le porte déjà en entier. */
    fun basculer(spans: List<StyleSpan>, start: Int, end: Int, attribut: Attribut): List<StyleSpan> =
        apply(spans, start, end, null, null, attribut = attribut, valeur = !entierementEn(spans, start, end, attribut))

    /**
     * Retire toute mise en forme sur l'intervalle donné.
     *
     * « Toute » : tout ce que l'utilisateur voit et peut reposer d'un bouton — styles du menu
     * « Styles » compris (code en ligne, machine à écrire, majuscules, D-061). Les champs inconnus
     * d'une version plus récente restent (D-040) — cette version ne les affiche pas, l'utilisateur
     * ne sait donc pas qu'il les efface, et ne pourrait pas les remettre.
     */
    fun clear(spans: List<StyleSpan>, start: Int, end: Int): List<StyleSpan> {
        if (end <= start) return spans
        val result = mutableListOf<StyleSpan>()
        spans.forEach { span ->
            when {
                span.end <= start || span.start >= end -> result += span
                else -> {
                    if (span.start < start) result += span.copy(end = start)
                    if (span.end > end) result += span.copy(start = end)
                    if (span.inconnus.isNotEmpty()) {
                        result += StyleSpan(maxOf(span.start, start), minOf(span.end, end), inconnus = span.inconnus)
                    }
                }
            }
        }
        return normalize(result)
    }

    /**
     * Décale les intervalles après une modification du texte.
     * On repère la partie commune au début et à la fin pour situer le changement.
     */
    fun remap(spans: List<StyleSpan>, oldText: String, newText: String): List<StyleSpan> {
        if (spans.isEmpty() || oldText == newText) return spans
        return remapPar(spans, oldText.length, newText.length, 0, 0, oldText::get, newText::get)
    }

    /**
     * [remap] sans construire les deux textes : leurs longueurs, l'accès à leurs caractères, et ce
     * que l'appelant sait déjà être commun — au moins [prefixeConnu] caractères au début et
     * [suffixeConnu] à la fin. Même résultat que [remap] sur les textes complets ; sert au
     * remplacement en une passe de [PageWord.remplacerTout], qui sinon recomparerait tout le
     * texte à chaque occurrence.
     */
    internal fun remapPar(
        spans: List<StyleSpan>,
        oldLength: Int,
        newLength: Int,
        prefixeConnu: Int,
        suffixeConnu: Int,
        oldChar: (Int) -> Char,
        newChar: (Int) -> Char,
    ): List<StyleSpan> {
        val minLength = minOf(oldLength, newLength)
        var prefix = prefixeConnu.coerceIn(0, minLength)
        while (prefix < minLength && oldChar(prefix) == newChar(prefix)) prefix++

        var suffix = suffixeConnu.coerceIn(0, minLength - prefix)
        while (suffix < minLength - prefix &&
            oldChar(oldLength - 1 - suffix) == newChar(newLength - 1 - suffix)
        ) {
            suffix++
        }

        val removedEnd = oldLength - suffix          // fin de la zone supprimée (exclue)
        val delta = newLength - oldLength

        /**
         * Convention d'usage dans un éditeur : le texte tapé juste après une portion mise en
         * forme en hérite (la couleur continue sous le curseur), tandis que le texte tapé juste
         * avant reste neutre. Les deux se traduisent par un décalage de la position.
         */
        fun move(position: Int): Int = when {
            position < prefix -> position
            position >= removedEnd -> position + delta
            else -> prefix // à l'intérieur de la zone remplacée
        }

        return normalize(
            spans.mapNotNull { span ->
                val start = move(span.start).coerceIn(0, newLength)
                val end = move(span.end).coerceIn(0, newLength)
                if (end <= start) null else span.copy(start = start, end = end)
            }
        )
    }

    /** Trie, retire les intervalles vides et fusionne ceux qui se touchent à l'identique. */
    fun normalize(spans: List<StyleSpan>): List<StyleSpan> {
        val sorted = spans.filterNot { it.isEmpty }.sortedBy { it.start }
        if (sorted.size < 2) return sorted

        val merged = mutableListOf(sorted.first())
        sorted.drop(1).forEach { span ->
            val previous = merged.last()
            if (previous.end == span.start && previous.memeStyleQue(span)) {
                merged[merged.lastIndex] = previous.copy(end = span.end)
            } else {
                merged += span
            }
        }
        return merged
    }

    /** Style effectif à une position donnée (utilisé pour afficher l'état de la barre d'outils). */
    fun styleAt(spans: List<StyleSpan>, position: Int): StyleSpan? =
        spans.firstOrNull { position >= it.start && position < it.end }

    /**
     * Portion mise en forme que le curseur touche, s'il y en a une.
     *
     * Employée par « Effacer le style » quand rien n'est sélectionné : sans elle, la seule chose
     * que l'on savait faire dans ce cas était d'effacer la mise en forme du bloc **entier** —
     * poser le curseur dans un mot coloré et vouloir le décolorer effaçait toutes les couleurs
     * du paragraphe.
     *
     * La position juste **après** une portion compte aussi, exactement comme pour l'affichage de
     * la barre d'outils : un curseur posé à la fin d'un mot coloré est encore « dans » ce mot du
     * point de vue de l'utilisateur.
     */
    fun spanTouching(spans: List<StyleSpan>, position: Int): StyleSpan? =
        styleAt(spans, position) ?: spans.firstOrNull { position == it.end }

    /**
     * Portion de texte visée par la barre de mise en forme.
     *
     * Trois cas, et le troisième est celui qui manquait jusqu'à la 1.2 :
     * - **une sélection** ([debut] < [fin]) : elle, et rien d'autre ;
     * - **pas de sélection, on applique** une couleur ou une taille : tout le bloc, par
     *   commodité — c'est le geste courant, « colorer ce paragraphe » ;
     * - **pas de sélection, on efface** ([effacer]) : uniquement la portion mise en forme sous
     *   le curseur. Étendre l'effacement au bloc entier détruisait toutes les couleurs du
     *   paragraphe alors qu'on voulait décolorer un seul mot.
     *
     * Appliquer et effacer ne sont volontairement **pas** symétriques : la première action se
     * corrige d'un geste, la seconde emporte un travail de mise en forme qu'il faut refaire
     * entièrement.
     *
     * Retourne `null` quand il n'y a rien à faire — l'appelant grise alors le bouton plutôt que
     * de le laisser muet.
     */
    fun cible(
        longueur: Int,
        debut: Int,
        fin: Int,
        spans: List<StyleSpan>,
        effacer: Boolean
    ): IntRange? {
        val curseur = debut.coerceIn(0, longueur)
        if (fin > debut) {
            val borne = fin.coerceIn(curseur, longueur)
            return if (borne > curseur) curseur..borne else null
        }
        if (!effacer) return if (longueur == 0) null else 0..longueur
        val portion = spanTouching(spans, curseur) ?: return null
        val gauche = portion.start.coerceIn(0, longueur)
        val droite = portion.end.coerceIn(gauche, longueur)
        return if (droite > gauche) gauche..droite else null
    }
}
