package com.note36.app.data

import java.util.UUID
import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KeepGeneratedSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient
import kotlinx.serialization.json.JsonObject

/** Un élément est soit un dossier, soit une note : les deux vivent dans le même espace. */
@Serializable
enum class ItemType { FOLDER, NOTE }

/**
 * Types de blocs disponibles dans une note.
 *
 * `IMAGE` est ajouté **en fin d'énumération** : kotlinx.serialization écrit les valeurs par leur
 * nom, donc l'ordre n'a pas d'importance pour la relecture — mais un `.36note` produit par une
 * version récente et ouvert par une ancienne rencontrerait une valeur inconnue. C'est assumé :
 * une sauvegarde ne se relit pas avec une version antérieure à celle qui l'a écrite.
 */
@Serializable
enum class BlockType { TEXT, BULLET, NUMBERED, TABLE, IMAGE }

/**
 * Une image insérée dans une note.
 *
 * Le bloc ne porte que cette référence ; les octets vivent dans un fichier à part (voir
 * `ImageStore`). [key] est la clé AES de cette image, en base64 — elle est **dans le bloc**, donc
 * chiffrée avec lui quand la note est protégée, et elle voyage avec lui d'un coffre à l'autre.
 *
 * [width] et [height] sont conservées pour réserver la place avant que l'image ne soit décodée :
 * sans elles, l'affichage sursaute à chaque chargement.
 */
@OptIn(ExperimentalSerializationApi::class)
@KeepGeneratedSerializer
@Serializable(with = ImageRef.Serialiseur::class)
data class ImageRef(
    val id: String,
    val key: String,
    val mime: String = "image/jpeg",
    val width: Int = 0,
    val height: Int = 0,
    /**
     * Ancienne largeur d'affichage, en fraction de l'écran (1.5 à 1.20). **Plus lue** depuis la
     * 1.22 : elle valait pour le téléphone ET le PC, et c'était justement le problème — une image
     * en pleine largeur sur le téléphone était énorme sur le PC, une image réduite sur le PC
     * minuscule sur le téléphone. Gardée pour relire les anciennes notes sans erreur.
     */
    val scale: Float = 1f,
    /**
     * Augmente à chaque rotation (1.17). Le fichier est réécrit à l'endroit, sous le même
     * identifiant : sans ce compteur, les écrans qui gardent l'image décodée par identifiant
     * continueraient d'afficher l'ancienne orientation.
     */
    val version: Int = 0,
    /**
     * Largeur choisie **sur le téléphone**, en fraction de la largeur de l'écran (1.22).
     * 0 = automatique : l'image entière, aussi grande que possible.
     *
     * C'est une **taille d'affichage**, pas un redimensionnement du fichier : réduire une image
     * ne dégrade jamais la photo, et revenir en automatique retrouve la pleine résolution.
     */
    val largeurTelephone: Float = 0f,
    /**
     * Largeur choisie **dans le navigateur**, en pixels CSS (1.22). 0 = automatique.
     *
     * Le téléphone et le PC ont chacun la leur : leurs écrans n'ont ni la même taille ni les mêmes
     * proportions, et une taille commune était forcément mauvaise d'un côté (1.21).
     */
    val largeurPc: Int = 0,
    /** Champs inconnus d'une version plus récente, réécrits tels quels (FR-089). */
    @Transient val inconnus: JsonObject = AUCUN_INCONNU
) {
    /** Champs connus par le sérialiseur généré, les autres dans [inconnus] (FR-089). */
    internal object Serialiseur : AvecInconnus<ImageRef>(generatedSerializer(), { it.inconnus }, { v, x -> v.copy(inconnus = x) })


    /** Largeur sur hauteur ; 4/3 tant que les dimensions sont inconnues. */
    val rapport: Float get() = if (width > 0 && height > 0) width.toFloat() / height else 4f / 3f

    /**
     * Largeur à l'écran du téléphone, en dp, pour [disponible] dp de large, une hauteur utile de
     * [hauteurMax] dp et une densité de [densite] pixels par dp.
     *
     * - **Automatique** : l'image entière, adaptée à l'écran — toute la largeur, dans la limite
     *   de la hauteur — mais **jamais au-delà de sa taille d'origine** (1.23) : une petite image
     *   n'est pas étirée.
     * - **Choisie** : de 15 % de l'écran jusqu'à la taille d'origine, même plus large que
     *   l'écran (l'image défile alors de côté). La taille d'origine est un pixel de l'image pour
     *   un pixel de l'écran, comme une visionneuse de photos à 100 %.
     */
    fun largeurSurTelephone(disponible: Float, hauteurMax: Float, densite: Float): Float {
        val origine = largeurOrigine(densite)
        val auto = minOf(disponible, hauteurMax * rapport, origine).coerceAtLeast(0f)
        if (largeurTelephone <= 0f) return auto
        val maximum = maxOf(origine.takeIf { it.isFinite() } ?: disponible, auto)
        return (largeurTelephone * disponible).coerceIn(minOf(FRACTION_MIN * disponible, auto), maximum)
    }

    /** Taille d'origine, en dp (ou en pixels CSS avec une densité de 1) ; infinie si inconnue. */
    fun largeurOrigine(densite: Float): Float =
        if (width > 0 && densite > 0f) width / densite else Float.POSITIVE_INFINITY

    companion object {
        /** En dessous de 15 % de l'écran, l'image ne se ressaisit plus au doigt. */
        const val FRACTION_MIN = 0.15f

        /** Part de la hauteur de l'écran qu'une image peut occuper, pour rester visible en entier. */
        const val PART_HAUTEUR = 0.75f

        /** Plafond d'une largeur PC venue du réseau. */
        const val LARGEUR_PC_MAX = 4000
    }
}

/** Contenu d'un tableau : une liste de lignes, chaque ligne étant une liste de cellules. */
@OptIn(ExperimentalSerializationApi::class)
@KeepGeneratedSerializer
@Serializable(with = TableData.Serialiseur::class)
data class TableData(
    val rows: List<List<String>> = listOf(listOf("", ""), listOf("", "")),
    val headerRow: Boolean = true,
    /** Mises en forme des cellules, indexées « ligne:colonne ». */
    val cellSpans: Map<String, List<StyleSpan>> = emptyMap(),
    /**
     * Images des cellules (1.27, décision D-064 partagée avec 36Note pour Windows), indexées
     * « ligne:colonne » comme [cellSpans] : pour chaque cellule, ses images **dans l'ordre
     * d'affichage**, posées sous son texte. Chaque [ImageRef] a exactement la forme de celle d'un
     * bloc `IMAGE` — son propre fichier chiffré, sa propre clé, ses deux largeurs.
     *
     * ⚠️ Écrit **seulement s'il n'est pas vide** (`@EncodeDefault(NEVER)`), et une cellule sans
     * image n'a pas d'entrée (jamais de liste vide, voir [setCellImages]) : une note sans images
     * de cellule ne change pas d'un octet, ni son empreinte de synchronisation.
     */
    @EncodeDefault(EncodeDefault.Mode.NEVER) val cellImages: Map<String, List<ImageRef>> = emptyMap(),
    /** Champs inconnus d'une version plus récente, réécrits tels quels (FR-089). */
    @Transient val inconnus: JsonObject = AUCUN_INCONNU
) {
    /** Champs connus par le sérialiseur généré, les autres dans [inconnus] (FR-089). */
    internal object Serialiseur : AvecInconnus<TableData>(generatedSerializer(), { it.inconnus }, { v, x -> v.copy(inconnus = x) })


    val rowCount: Int get() = rows.size
    val colCount: Int get() = rows.firstOrNull()?.size ?: 0

    fun spansAt(row: Int, col: Int): List<StyleSpan> = cellSpans[cellKey(row, col)].orEmpty()

    /** Images de la cellule, dans l'ordre d'affichage (D-064). */
    fun imagesAt(row: Int, col: Int): List<ImageRef> = cellImages[cellKey(row, col)].orEmpty()

    /**
     * Toutes les images des cellules : par ligne, puis par colonne **en nombres** (« 10:0 » après
     * « 2:1 »), puis dans l'ordre de la cellule. C'est l'ordre dans lequel elles entrent dans
     * `Item.imageIds`, le même que `TableData::images_des_cellules` du PC (D-064) : une clé
     * illisible ou négative est laissée de côté (le PC lit des entiers non signés), et deux clés
     * qui désignent la même cellule (« 2:1 », « 02:1 ») suivent l'ordre de leur texte, comme la
     * `BTreeMap` du PC.
     */
    fun toutesLesImages(): List<ImageRef> {
        if (cellImages.isEmpty()) return emptyList()
        return cellImages.entries
            .mapNotNull { (cle, images) -> parseKey(cle)?.takeIf { it.first >= 0 && it.second >= 0 }?.let { Triple(it, cle, images) } }
            .sortedWith(compareBy({ it.first.first }, { it.first.second }, { it.second }))
            .flatMap { it.third }
    }

    /** Pose les images d'une cellule ; une liste vide retire l'entrée (jamais de `[]` écrit). */
    fun setCellImages(row: Int, col: Int, images: List<ImageRef>): TableData {
        val updated = cellImages.toMutableMap()
        if (images.isEmpty()) updated.remove(cellKey(row, col)) else updated[cellKey(row, col)] = images
        return copy(cellImages = updated)
    }

    /** Ajoute une image à la fin de la cellule (sous son texte et ses autres images). */
    fun ajouterImage(row: Int, col: Int, image: ImageRef): TableData =
        setCellImages(row, col, imagesAt(row, col) + image)

    /** Retire l'image [id], où qu'elle soit dans le tableau. */
    fun retirerImage(id: String): TableData {
        if (cellImages.values.none { liste -> liste.any { it.id == id } }) return this
        val updated = cellImages.mapValues { (_, liste) -> liste.filterNot { it.id == id } }.filterValues { it.isNotEmpty() }
        return copy(cellImages = updated)
    }

    /** Remplace l'image [id] par ce que rend [transformation] (taille, rotation). */
    fun modifierImage(id: String, transformation: (ImageRef) -> ImageRef): TableData {
        if (cellImages.values.none { liste -> liste.any { it.id == id } }) return this
        return copy(cellImages = cellImages.mapValues { (_, liste) -> liste.map { if (it.id == id) transformation(it) else it } })
    }

    /** L'image [id] et sa cellule, si elle est dans ce tableau. */
    fun trouverImage(id: String): Pair<Pair<Int, Int>, ImageRef>? {
        cellImages.forEach { (cle, liste) ->
            val image = liste.firstOrNull { it.id == id } ?: return@forEach
            val position = parseKey(cle) ?: return@forEach
            return position to image
        }
        return null
    }

    /**
     * Réécrit les clés d'une carte « ligne:colonne » après un déplacement de lignes ou de
     * colonnes ; `null` = la cellule disparaît. Sert aux mises en forme ET aux images (D-064) :
     * une insertion qui ne décalerait que l'une des deux laisserait l'image sur la mauvaise case.
     */
    private fun <V> deplacerCles(carte: Map<String, V>, transform: (row: Int, col: Int) -> Pair<Int, Int>?): Map<String, V> {
        if (carte.isEmpty()) return carte
        val moved = mutableMapOf<String, V>()
        carte.forEach { (key, valeur) ->
            val (row, col) = parseKey(key) ?: return@forEach
            transform(row, col)?.let { (newRow, newCol) ->
                moved[cellKey(newRow, newCol)] = valeur
            }
        }
        return moved
    }

    /** Mises en forme et images déplacées ensemble. */
    private fun deplacer(rows: List<List<String>>, transform: (row: Int, col: Int) -> Pair<Int, Int>?): TableData =
        copy(rows = rows, cellSpans = deplacerCles(cellSpans, transform), cellImages = deplacerCles(cellImages, transform))

    fun addRow(): TableData = copy(rows = rows + listOf(List(colCount.coerceAtLeast(1)) { "" }))

    fun addColumn(): TableData = copy(rows = rows.map { it + "" })

    /**
     * Insère une ligne vide **à la position** [index] : les lignes suivantes descendent d'un cran.
     *
     * Les mises en forme des cellules descendent avec elles. C'est tout l'intérêt de passer par
     * ici plutôt que de glisser une ligne dans la liste : les couleurs sont indexées
     * « ligne:colonne », et une insertion qui ne les décalerait pas laisserait chaque couleur
     * sur la cellule d'au-dessus.
     *
     * [index] est ramené dans les bornes : insérer « après la dernière ligne » est un ajout.
     */
    fun insertRow(index: Int): TableData {
        val position = index.coerceIn(0, rowCount)
        val vide = List(colCount.coerceAtLeast(1)) { "" }
        return deplacer(rows.toMutableList().apply { add(position, vide) }) { row, col ->
            (if (row >= position) row + 1 else row) to col
        }
    }

    /** Insère une colonne vide à la position [index], mises en forme décalées comprises. */
    fun insertColumn(index: Int): TableData {
        val position = index.coerceIn(0, colCount)
        return deplacer(rows.map { ligne -> ligne.toMutableList().apply { add(position.coerceAtMost(size), "") } }) { row, col ->
            row to (if (col >= position) col + 1 else col)
        }
    }

    /**
     * Peut-on insérer une ligne **au-dessus** de celle-ci ?
     *
     * Non au-dessus de la ligne d'en-tête : la nouvelle ligne vide prendrait sa place et
     * deviendrait l'en-tête, tandis que les titres de colonnes glisseraient parmi les données —
     * et le tri, qui laisse l'en-tête en place, les mélangerait au premier appui.
     */
    fun peutInsererAuDessus(row: Int): Boolean = !(headerRow && row == 0)

    fun removeRow(index: Int): TableData = when {
        rowCount <= 1 -> this
        else -> deplacer(rows.filterIndexed { i, _ -> i != index }) { row, col ->
            when {
                row == index -> null
                row > index -> (row - 1) to col
                else -> row to col
            }
        }
    }

    fun removeColumn(index: Int): TableData = when {
        colCount <= 1 -> this
        else -> deplacer(rows.map { row -> row.filterIndexed { i, _ -> i != index } }) { row, col ->
            when {
                col == index -> null
                col > index -> row to (col - 1)
                else -> row to col
            }
        }
    }

    fun setCellSpans(row: Int, col: Int, spans: List<StyleSpan>): TableData {
        val updated = cellSpans.toMutableMap()
        if (spans.isEmpty()) updated.remove(cellKey(row, col)) else updated[cellKey(row, col)] = spans
        return copy(cellSpans = updated)
    }

    /**
     * Trie les lignes de données sur une colonne. Les valeurs numériques sont comparées
     * comme des nombres (« 10 » après « 9 »), le reste par ordre alphabétique.
     * La ligne d'en-tête, si elle existe, reste en place.
     */
    fun sortByColumn(column: Int, ascending: Boolean): TableData {
        if (column !in 0 until colCount) return this
        val firstDataRow = if (headerRow) 1 else 0
        if (rows.size - firstDataRow < 2) return this

        val header = rows.take(firstDataRow)

        // Tri respectant l'alphabet français : « Écrou » se place entre « Clou » et « Vis »,
        // ce que ne fait pas une comparaison caractère par caractère.
        val collator = java.text.Collator.getInstance(java.util.Locale.FRANCE).apply {
            strength = java.text.Collator.SECONDARY
        }

        // Le choix « nombres ou texte » est fait une fois pour toute la colonne : décidé
        // paire par paire, il produirait un ordre incohérent (et ferait échouer le tri de Java).
        val values = rows.drop(firstDataRow).map { it.getOrElse(column) { "" }.trim() }
        val numericColumn = values.any { it.isNotEmpty() } &&
            values.all { it.isEmpty() || it.replace(',', '.').toDoubleOrNull() != null }

        val comparator = Comparator<List<String>> { a, b ->
            val left = a.getOrElse(column) { "" }.trim()
            val right = b.getOrElse(column) { "" }.trim()
            when {
                left.isEmpty() && right.isEmpty() -> 0
                left.isEmpty() -> 1  // les cellules vides finissent en bas
                right.isEmpty() -> -1
                numericColumn -> {
                    val leftNumber = left.replace(',', '.').toDoubleOrNull() ?: 0.0
                    val rightNumber = right.replace(',', '.').toDoubleOrNull() ?: 0.0
                    leftNumber.compareTo(rightNumber)
                }

                else -> collator.compare(left, right)
            }
        }
        val effective = if (ascending) comparator else comparator.reversed()
        // On trie en gardant la trace des positions d'origine : les mises en forme
        // des cellules doivent suivre leur ligne.
        val sorted = rows.drop(firstDataRow).withIndex().sortedWith { a, b ->
            effective.compare(a.value, b.value)
        }
        val newRowOf = sorted.withIndex().associate { (position, entry) ->
            (firstDataRow + entry.index) to (firstDataRow + position)
        }

        return deplacer(header + sorted.map { it.value }) { row, col ->
            if (row < firstDataRow) row to col else newRowOf[row]?.let { it to col }
        }
    }

    fun setCell(row: Int, col: Int, value: String): TableData {
        val previous = rows.getOrNull(row)?.getOrNull(col) ?: ""
        val updated = copy(
            rows = rows.mapIndexed { r, line ->
                if (r != row) line else line.mapIndexed { c, cell -> if (c == col) value else cell }
            }
        )
        // La mise en forme suit le texte modifié
        val spans = spansAt(row, col)
        return if (spans.isEmpty()) updated
        else updated.setCellSpans(row, col, TextStyles.remap(spans, previous, value))
    }

    companion object {
        fun of(rows: Int, cols: Int, headerRow: Boolean): TableData = TableData(
            rows = List(rows.coerceAtLeast(1)) { List(cols.coerceAtLeast(1)) { "" } },
            headerRow = headerRow
        )

        fun cellKey(row: Int, col: Int): String = "$row:$col"

        fun parseKey(key: String): Pair<Int, Int>? {
            val parts = key.split(':')
            val row = parts.getOrNull(0)?.toIntOrNull() ?: return null
            val col = parts.getOrNull(1)?.toIntOrNull() ?: return null
            return row to col
        }
    }
}

/**
 * Mise en forme appliquée à une portion de texte.
 *
 * [colorIndex] renvoie à la palette de l'application (null = couleur par défaut),
 * [sizeStep] est un cran de taille : -2 très petit … 0 normal … +3 très grand.
 * [bold], [italic], [underline], [strike] : gras, italique, souligné, barré (1.14).
 * [highlight] : surligneur, une teinte de la palette (1.16).
 * [position] : 1 exposant, -1 indice, 0 normal (1.16).
 * [taillePt] : taille en points choisie dans la liste du ruban ; prime sur [sizeStep] (1.16).
 * [code], [mono], [majuscules] : menu « Styles » (1.27, décision D-061 du dépôt Windows) — code
 * en ligne (chasse fixe sur un fond gris), machine à écrire (chasse fixe), majuscules (affichage
 * seulement : le texte enregistré, copié, cherché garde sa casse).
 *
 * ⚠️ Ces trois-là ne sont écrits **que s'ils sont vrais** (`@EncodeDefault(NEVER)`) : avec
 * `encodeDefaults = true`, un `"code":false` écrit partout changerait les octets de toutes les
 * notes existantes et leur empreinte de synchronisation, que le PC calcule sans eux.
 *
 * Les quatre drapeaux ont une valeur par défaut : une note ou une sauvegarde écrite avant la 1.14
 * se relit sans eux, et une version antérieure de 36Note ignore ces champs qu'elle ne connaît
 * pas (`ignoreUnknownKeys`) — le texte s'y affiche simplement sans gras ni italique.
 */
@OptIn(ExperimentalSerializationApi::class)
@KeepGeneratedSerializer
@Serializable(with = StyleSpan.Serialiseur::class)
data class StyleSpan(
    val start: Int,
    val end: Int,
    val colorIndex: Int? = null,
    val sizeStep: Int = 0,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val strike: Boolean = false,
    val highlight: Int? = null,
    val position: Int = 0,
    val taillePt: Int? = null,
    /** Code en ligne (D-061) : chasse fixe sur un fond gris. Écrit seulement s'il est vrai. */
    @EncodeDefault(EncodeDefault.Mode.NEVER) val code: Boolean = false,
    /** Machine à écrire (D-061) : chasse fixe, sans fond. Écrit seulement s'il est vrai. */
    @EncodeDefault(EncodeDefault.Mode.NEVER) val mono: Boolean = false,
    /** Majuscules (D-061), à l'affichage seulement. Écrit seulement s'il est vrai. */
    @EncodeDefault(EncodeDefault.Mode.NEVER) val majuscules: Boolean = false,
    /** Champs inconnus d'une version plus récente, réécrits tels quels (FR-089). */
    @Transient val inconnus: JsonObject = AUCUN_INCONNU
) {
    /** Champs connus par le sérialiseur généré, les autres dans [inconnus] (FR-089). */
    internal object Serialiseur : AvecInconnus<StyleSpan>(generatedSerializer(), { it.inconnus }, { v, x -> v.copy(inconnus = x) })


    /*
     * ⚠️ Toute nouvelle propriété doit entrer ici ET dans `memeStyleQue` : oubliée dans
     * `isEmpty`, une portion qui ne porte qu'elle serait jetée ; oubliée dans `memeStyleQue`,
     * deux portions différentes fusionneraient.
     *
     * Les champs inconnus en font partie (D-040) : un attribut qu'une version plus récente a
     * posé est un style que cette version ne sait pas afficher, pas une absence de style. Une
     * portion qui ne porte que lui n'est pas vide, et deux portions ne fusionnent que si leurs
     * champs inconnus sont égaux — sinon celui de la première s'étendrait à la seconde.
     */
    val isEmpty: Boolean
        get() = end <= start ||
            (colorIndex == null && sizeStep == 0 && !bold && !italic && !underline && !strike &&
                highlight == null && position == 0 && taillePt == null && !code && !mono && !majuscules &&
                inconnus.isEmpty())

    /** Mêmes attributs, quelles que soient les bornes : deux portions qui se touchent fusionnent. */
    fun memeStyleQue(autre: StyleSpan): Boolean =
        colorIndex == autre.colorIndex && sizeStep == autre.sizeStep && bold == autre.bold &&
            italic == autre.italic && underline == autre.underline && strike == autre.strike &&
            highlight == autre.highlight && position == autre.position && taillePt == autre.taillePt &&
            code == autre.code && mono == autre.mono && majuscules == autre.majuscules &&
            inconnus == autre.inconnus

    fun a(attribut: Attribut): Boolean = when (attribut) {
        Attribut.GRAS -> bold
        Attribut.ITALIQUE -> italic
        Attribut.SOULIGNE -> underline
        Attribut.BARRE -> strike
        Attribut.EXPOSANT -> position == 1
        Attribut.INDICE -> position == -1
        Attribut.CODE -> code
        Attribut.MONO -> mono
        Attribut.MAJUSCULES -> majuscules
    }
}

/** Les attributs de texte qui s'activent et se désactivent d'un bouton. */
enum class Attribut(val cle: String) {
    GRAS("gras"), ITALIQUE("italique"), SOULIGNE("souligne"), BARRE("barre"),
    EXPOSANT("exposant"), INDICE("indice"),
    /** Menu « Styles » (1.27, D-061) : mêmes clés que le PC (`Attribut::cle`) et `/api/style`. */
    CODE("code"), MONO("mono"), MAJUSCULES("majuscules");

    companion object {
        fun depuis(cle: String?): Attribut? = entries.firstOrNull { it.cle == cle }
    }
}

/** Bloc élémentaire d'une note. */
@OptIn(ExperimentalSerializationApi::class)
@KeepGeneratedSerializer
@Serializable(with = Block.Serialiseur::class)
data class Block(
    val id: String = UUID.randomUUID().toString(),
    val type: BlockType = BlockType.TEXT,
    /** Texte du bloc ; pour un bloc `IMAGE`, sa légende. */
    val text: String = "",
    val table: TableData? = null,
    val spans: List<StyleSpan> = emptyList(),
    /** Renseigné uniquement pour les blocs `IMAGE`. */
    val image: ImageRef? = null,
    /**
     * Alignement d'un paragraphe ou d'une liste (1.16) : `null` à gauche, sinon une valeur de
     * [Alignement]. Une chaîne et non l'énumération elle-même : une valeur inconnue (venue d'une
     * version future) se lit alors comme « à gauche » au lieu de faire échouer toute la note.
     */
    val alignement: String? = null,
    /**
     * Style de paragraphe (1.27, D-061) : [STYLE_CHAPEAU], [STYLE_CODE], ou une valeur d'une
     * version future, gardée et réécrite telle quelle (affichée comme un paragraphe normal).
     * Écrit **seulement s'il est présent**, comme le PC : une note sans style ne change pas d'un
     * octet, ni son empreinte de synchronisation.
     */
    @EncodeDefault(EncodeDefault.Mode.NEVER) val style: String? = null,
    /** Champs inconnus d'une version plus récente, réécrits tels quels (FR-089). */
    @Transient val inconnus: JsonObject = AUCUN_INCONNU
) {
    /** Champs connus par le sérialiseur généré, les autres dans [inconnus] (FR-089). */
    internal object Serialiseur : AvecInconnus<Block>(generatedSerializer(), { it.inconnus }, { v, x -> v.copy(inconnus = x) })

    /** Bloc de code (D-061) : un paragraphe au style [STYLE_CODE] (une liste n'en est jamais un). */
    val estCode: Boolean get() = type == BlockType.TEXT && style == STYLE_CODE

    /** Chapeau (D-061) : paragraphe ou liste au style [STYLE_CHAPEAU]. */
    val estChapeau: Boolean get() = style == STYLE_CHAPEAU && type != BlockType.TABLE && type != BlockType.IMAGE

    /**
     * Toutes les images de ce bloc : celle d'un bloc `IMAGE`, et celles des cellules d'un tableau
     * (D-064). C'est la liste que suivent `Item.imageIds`, l'export `.36note`, la synchronisation
     * et le ménage des fichiers : oublier les cellules ici, c'est une sauvegarde sans leurs images.
     */
    val images: List<ImageRef> get() = listOfNotNull(image) + (table?.toutesLesImages().orEmpty())

    companion object {
        /** Style de paragraphe « Chapeau » : paragraphe d'introduction, un peu plus grand. */
        const val STYLE_CHAPEAU = "chapeau"

        /** Style de paragraphe « Bloc de code » : lignes préformatées sur une bande grise. */
        const val STYLE_CODE = "code"
    }
}

/** Alignements possibles d'un paragraphe. */
enum class Alignement { CENTRE, DROITE, JUSTIFIE;
    companion object {
        fun depuis(valeur: String?): Alignement? = entries.firstOrNull { it.name == valeur }
    }
}

/** Tailles proposées par le ruban, en points, comme dans Word. */
val TAILLES_POINTS = listOf(8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72)

/**
 * Informations de verrouillage.
 * - [salt] : sel PBKDF2 (base64)
 * - [check] : jeton de vérification chiffré (permet de valider le mot de passe)
 * - [biometric] : clé AES enveloppée par le Keystore Android (déverrouillage biométrique)
 * - [autoRelock] : true = l'élément se reverrouille dès qu'on le quitte ;
 *   false = il reste ouvert jusqu'à la fermeture de l'application.
 * - [iterations] : itérations PBKDF2 employées pour ce verrou. La valeur est enregistrée pour
 *   que le paramètre puisse être relevé sur les nouveaux verrous sans rendre les anciens
 *   illisibles ; les fichiers antérieurs, dépourvus du champ, reprennent l'ancienne valeur.
 */
@OptIn(ExperimentalSerializationApi::class)
@KeepGeneratedSerializer
@Serializable(with = LockInfo.Serialiseur::class)
data class LockInfo(
    val salt: String,
    val check: String,
    val biometric: String? = null,
    val autoRelock: Boolean = false,
    val iterations: Int = Crypto.LEGACY_PBKDF2_ITERATIONS,
    /** Champs inconnus d'une version plus récente, réécrits tels quels (FR-089). */
    @Transient val inconnus: JsonObject = AUCUN_INCONNU
) {
    /** Champs connus par le sérialiseur généré, les autres dans [inconnus] (FR-089). */
    internal object Serialiseur : AvecInconnus<LockInfo>(generatedSerializer(), { it.inconnus }, { v, x -> v.copy(inconnus = x) })
}

/** Dossier ou note. */
@OptIn(ExperimentalSerializationApi::class)
@KeepGeneratedSerializer
@Serializable(with = Item.Serialiseur::class)
data class Item(
    val id: String = UUID.randomUUID().toString(),
    val parentId: String? = null,
    val type: ItemType = ItemType.NOTE,
    val title: String = "",
    val colorIndex: Int = 0,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
    /** Date d'expiration pour les notes temporaires (epoch ms), null = permanent. */
    val expiresAt: Long? = null,
    /** Contenu en clair (uniquement quand l'élément n'est pas chiffré). */
    val blocks: List<Block> = emptyList(),
    /** Contenu chiffré (base64 iv+ciphertext) quand l'élément est protégé. */
    val encrypted: String? = null,
    /** Id de l'élément détenant la clé (lui-même ou un dossier parent verrouillé). */
    val lockOwnerId: String? = null,
    /** Présent uniquement sur l'élément qui porte le mot de passe. */
    val lock: LockInfo? = null,
    val pinned: Boolean = false,
    /** Dernière consultation (ouverture de la note ou du dossier). */
    val openedAt: Long = 0L,
    /** Rang dans le classement manuel ; les plus petits d'abord. */
    val position: Int = 0,
    /**
     * Identifiants des images de cette note, tenus **hors du contenu chiffré**.
     *
     * ## Pourquoi cette redondance est nécessaire
     * La référence d'une image vit dans son bloc, donc à l'intérieur du contenu chiffré d'une
     * note protégée. Exporter une sauvegarde ne demande aucun mot de passe : sans cette liste,
     * l'export serait incapable de savoir **quels fichiers** accompagnent une note verrouillée,
     * et livrerait une sauvegarde amputée de ses images — le genre de perte qu'on ne découvre
     * qu'en restaurant.
     *
     * Ce qu'elle divulgue se limite au **nombre** d'images d'une note protégée : ni les octets,
     * ni la clé, qui restent dans le bloc chiffré.
     */
    val imageIds: List<String> = emptyList(),
    /** Champs inconnus d'une version plus récente, réécrits tels quels (FR-089). */
    @Transient val inconnus: JsonObject = AUCUN_INCONNU
) {
    /** Champs connus par le sérialiseur généré, les autres dans [inconnus] (FR-089). */
    internal object Serialiseur : AvecInconnus<Item>(generatedSerializer(), { it.inconnus }, { v, x -> v.copy(inconnus = x) })


    /** Date utilisée pour le tri « récent » : dernière modification ou consultation. */
    val lastActivity: Long get() = maxOf(updatedAt, openedAt, createdAt)

    val isFolder: Boolean get() = type == ItemType.FOLDER
    val isNote: Boolean get() = type == ItemType.NOTE
    val isProtected: Boolean get() = lock != null || lockOwnerId != null
}

/**
 * Identifiants des images de ces blocs : **d'abord** celles des blocs `IMAGE` (ordre des blocs),
 * **puis** celles des cellules, tableau par tableau ([TableData.toutesLesImages]) — l'ordre de
 * `images::referencees` du PC (D-064), vérifié par le vecteur croisé `images-de-cellule`. Mêler
 * les deux dans l'ordre des blocs changerait `imageIds`, donc l'empreinte de synchronisation, dès
 * qu'un tableau à images précède un bloc image. C'est le contenu de `Item.imageIds` ; sans image
 * de cellule, la même liste qu'avant la 1.27 (aucun dédoublonnage : une note relue ne doit pas
 * changer d'empreinte).
 */
fun idsDesImages(blocs: List<Block>): List<String> =
    blocs.mapNotNull { it.image?.id } + blocs.flatMap { b -> b.table?.toutesLesImages().orEmpty().map { it.id } }

/** Résultat de l'analyse d'un contenu importé (Markdown, HTML, Word…). */
data class ParsedNote(val title: String?, val blocks: List<Block>)

/** Format de fichier .36note (export / import entre appareils). */
@Serializable
data class Note36Document(
    val app: String = "36Note",
    val version: Int = 1,
    val exportedAt: Long = 0L,
    val items: List<Item> = emptyList(),
    /**
     * Les images, par identifiant, **telles qu'elles sont sur le disque : chiffrées**.
     *
     * On ne les déchiffre pas pour l'export, et c'est essentiel : la clé de chaque image vit
     * dans son bloc, lui-même chiffré quand la note est protégée. Une sauvegarde d'un coffre
     * reste donc illisible sans le mot de passe, images comprises, alors qu'une exportation qui
     * aurait « aplati » les images les aurait livrées en clair à côté d'un texte chiffré.
     *
     * Le champ a une valeur par défaut : un `.36note` écrit avant la 1.4 se relit sans lui.
     */
    val images: Map<String, String> = emptyMap()
)
