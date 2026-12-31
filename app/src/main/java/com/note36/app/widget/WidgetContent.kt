package com.note36.app.widget

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.TextStyles

/** Nature d'une ligne affichée par le widget. */
enum class LineKind { TEXTE, PUCE, NUMERO, TABLEAU, IMAGE }

/**
 * Une ligne telle que le widget l'affiche, et telle qu'on peut la rouvrir pour la corriger.
 *
 * [blockId] et [rang] forment ensemble l'identité de la ligne : c'est ce couple qui voyage dans
 * l'intention de clic et qui permet, au retour, de réécrire **exactement** la bonne ligne. Se
 * repérer par le texte affiché serait fragile — deux lignes identiques dans une liste de courses
 * ne sont pas rares.
 */
data class WidgetLine(
    val blockId: String,
    val rang: Int,
    val kind: LineKind,
    /** Ce que le widget affiche : puce ou numéro compris. */
    val affiche: String,
    /** Ce que l'on met dans le champ de saisie : le texte nu. */
    val brut: String
) {
    /**
     * Ni un tableau ni une image ne s'éditent depuis le bureau : le clic ouvre l'application.
     * Pour une image, le champ d'une ligne ne saurait de toute façon rien en faire.
     */
    val editable: Boolean get() = kind != LineKind.TABLEAU && kind != LineKind.IMAGE
}

/**
 * Projection d'une note en lignes, et retour.
 *
 * ## Pourquoi une projection, et pas simplement « tout le texte »
 * Une note de 36Note n'est pas une chaîne : c'est une suite de blocs typés, dont des tableaux et
 * des portions mises en forme. Concaténer le tout dans un seul champ de saisie, puis le
 * redécouper à l'enregistrement, détruirait les tableaux et déplacerait les couleurs — un widget
 * ne doit pas pouvoir abîmer ce que l'éditeur complet respecte.
 *
 * On projette donc **ligne par ligne**, chaque ligne sachant d'où elle vient, et l'on ne réécrit
 * jamais que la ligne touchée. Les blocs que le widget ne sait pas éditer restent intacts : ils
 * s'affichent, et un clic dessus renvoie vers l'application.
 *
 * Tout est pur : aucune dépendance à Android, donc entièrement testable.
 */
object WidgetContent {

    /** Nombre maximal de lignes construites : au-delà, le widget est illisible de toute façon. */
    const val LIGNES_MAX = 500

    fun lines(blocks: List<Block>): List<WidgetLine> {
        val resultat = mutableListOf<WidgetLine>()
        blocks.forEach { bloc ->
            when (bloc.type) {
                BlockType.TABLE -> {
                    val table = bloc.table ?: return@forEach
                    table.rows.forEachIndexed { index, cellules ->
                        resultat += WidgetLine(
                            blockId = bloc.id,
                            rang = index,
                            kind = LineKind.TABLEAU,
                            affiche = cellules.joinToString("  ·  ") { it.ifBlank { "—" } },
                            brut = cellules.joinToString("\t")
                        )
                    }
                }

                BlockType.BULLET, BlockType.NUMBERED -> {
                    // « Une ligne = un élément » : c'est la convention du modèle, et c'est aussi
                    // ce qui rend chaque élément corrigeable séparément depuis le bureau.
                    decouper(bloc.text).forEachIndexed { index, ligne ->
                        val puce = if (bloc.type == BlockType.BULLET) "•  " else "${index + 1}.  "
                        resultat += WidgetLine(
                            blockId = bloc.id,
                            rang = index,
                            kind = if (bloc.type == BlockType.BULLET) LineKind.PUCE else LineKind.NUMERO,
                            affiche = puce + ligne,
                            brut = ligne
                        )
                    }
                }

                /*
                 * Une image se signale, elle ne s'affiche pas.
                 *
                 * `RemoteViews` sait poser une image (`setImageViewBitmap`), mais dans une
                 * collection chaque ligne traverse le pont de liaison entre processus, dont le
                 * budget est de l'ordre du mégaoctet : quelques vignettes suffiraient à faire
                 * tomber le widget avec une `TransactionTooLargeException`. On affiche donc la
                 * légende, et le clic ouvre l'application.
                 */
                BlockType.IMAGE -> resultat += WidgetLine(
                    blockId = bloc.id,
                    rang = 0,
                    kind = LineKind.IMAGE,
                    affiche = "🖼  " + bloc.text.trim().ifBlank { "Image" },
                    brut = bloc.text
                )

                BlockType.TEXT -> {
                    // Un paragraphe reste d'un seul tenant : le couper à chaque retour à la ligne
                    // ferait de chaque alinéa une ligne à éditer isolément, ce qui n'a pas de sens
                    // pour du texte suivi.
                    if (bloc.text.isNotBlank() || blocks.size == 1) {
                        resultat += WidgetLine(
                            blockId = bloc.id,
                            rang = 0,
                            kind = LineKind.TEXTE,
                            affiche = bloc.text,
                            brut = bloc.text
                        )
                    }
                }
            }
            if (resultat.size >= LIGNES_MAX) return resultat.take(LIGNES_MAX)
        }
        return resultat
    }

    /**
     * Réécrit une seule ligne.
     *
     * La mise en forme suit le texte : `TextStyles.remap` est exactement ce que l'éditeur du
     * téléphone applique à chaque frappe. L'employer ici garantit qu'un mot coloré depuis
     * l'application ne se retrouve pas décalé parce qu'on a corrigé une faute depuis le bureau.
     *
     * [ancien] est ce que la fenêtre a lu ou écrit à cet endroit en dernier (plusieurs lignes, si on
     * y a tapé des retours). La liste revient inchangée s'il n'y est plus : la note a été modifiée
     * ailleurs entre-temps, et écrire à ce rang écraserait une autre ligne.
     */
    fun replaceLine(blocks: List<Block>, blockId: String, rang: Int, nouveau: String, ancien: String? = null): List<Block> {
        val propre = nouveau.replace("\r", "")
        return blocks.map { bloc ->
            if (bloc.id != blockId) return@map bloc
            when (bloc.type) {
                // Ni un tableau ni une image ne s'éditent d'ici : on ne touche à rien plutôt que
                // d'inventer un découpage des cellules, ou de confondre une légende et un fichier.
                BlockType.TABLE, BlockType.IMAGE -> bloc

                BlockType.TEXT -> if (ancien != null && bloc.text != ancien) bloc else bloc.copy(
                    text = propre,
                    spans = TextStyles.remap(bloc.spans, bloc.text, propre)
                )

                BlockType.BULLET, BlockType.NUMBERED -> {
                    val lignes = bloc.text.split("\n") // vidée, une liste garde sa ligne en cours de saisie
                    if (rang !in lignes.indices) return@map bloc
                    val attendu = (ancien ?: lignes[rang]).split("\n")
                    if (lignes.drop(rang).take(attendu.size) != attendu) return@map bloc
                    // Un retour à la ligne collé depuis le presse-papiers donne deux éléments
                    // d'un coup, puisque les éléments sont justement séparés par des retours à
                    // la ligne : c'est ce qu'on attend en collant une liste dans une liste.
                    val texte = (lignes.take(rang) + propre + lignes.drop(rang + attendu.size)).joinToString("\n")
                    bloc.copy(text = texte, spans = TextStyles.remap(bloc.spans, bloc.text, texte))
                }
            }
        }
    }

    /**
     * Ajoute une ligne à la fin de la note.
     *
     * Le type suit le dernier bloc : ajouter à la suite d'une liste à puces donne une puce de
     * plus, pas un paragraphe orphelin collé sous la liste. C'est le geste attendu quand on
     * ajoute « pain » à une liste de courses depuis le bureau.
     */
    fun append(blocks: List<Block>, texte: String, nouvelId: () -> String): List<Block> {
        val propre = texte.trim().replace("\r", "")
        if (propre.isEmpty()) return blocks
        val dernier = blocks.lastOrNull()

        if (dernier != null && (dernier.type == BlockType.BULLET || dernier.type == BlockType.NUMBERED)) {
            val texteFinal = if (dernier.text.isBlank()) propre else dernier.text + "\n" + propre
            return blocks.dropLast(1) + dernier.copy(
                text = texteFinal,
                spans = TextStyles.remap(dernier.spans, dernier.text, texteFinal)
            )
        }

        // Un unique bloc de texte vide, c'est une note qu'on vient de créer : on la remplit
        // plutôt que d'ajouter un second bloc sous une ligne blanche.
        if (blocks.size == 1 && dernier != null && dernier.type == BlockType.TEXT && dernier.text.isBlank()) {
            return listOf(dernier.copy(text = propre))
        }

        return blocks + Block(id = nouvelId(), type = BlockType.TEXT, text = propre)
    }

    /**
     * Découpe le texte d'une liste en éléments.
     *
     * `split` sur une chaîne vide renvoie une liste d'un élément vide, ce qui ferait apparaître
     * une puce fantôme dans le widget pour une liste qu'on vient de créer.
     */
    private fun decouper(texte: String): List<String> =
        if (texte.isEmpty()) emptyList() else texte.split("\n")
}
