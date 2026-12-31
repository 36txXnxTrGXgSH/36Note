package com.note36.app.data

/**
 * Copier-coller de cellules de tableau (1.19).
 *
 * Ce qui est copié part sous deux formes, comme le fait Excel : du **texte tabulé** (une ligne
 * par ligne du tableau, les cellules séparées par une tabulation) que toute application sait
 * coller, et un **`<table>` HTML** qui garde les couleurs et le gras, lu de préférence par le
 * navigateur, Word ou Excel. Le collage relit le texte tabulé.
 */
object CopieTableau {

    /** Bornes d'un rectangle de cellules, inclusives. */
    data class Rectangle(val l0: Int, val c0: Int, val l1: Int, val c1: Int) {
        val lignes: Int get() = l1 - l0 + 1
        val colonnes: Int get() = c1 - c0 + 1
        val cellules: Int get() = lignes * colonnes

        fun contient(l: Int, c: Int): Boolean = l in l0..l1 && c in c0..c1

        companion object {
            /** Rectangle tendu entre deux cellules, dans n'importe quel ordre. */
            fun entre(a: Pair<Int, Int>, b: Pair<Int, Int>): Rectangle =
                Rectangle(minOf(a.first, b.first), minOf(a.second, b.second), maxOf(a.first, b.first), maxOf(a.second, b.second))

            fun tout(table: TableData): Rectangle =
                Rectangle(0, 0, (table.rowCount - 1).coerceAtLeast(0), (table.colCount - 1).coerceAtLeast(0))
        }
    }

    /**
     * Les cellules du rectangle, en tableau autonome : textes, mises en forme et images (D-064)
     * recalés en 0:0. Les images gardent ici leurs références d'origine : qui les colle ailleurs
     * doit d'abord en faire des copies ([ImageStore.dupliquer]), un fichier par référence.
     */
    fun extraire(table: TableData, r: Rectangle): TableData {
        val l1 = r.l1.coerceAtMost(table.rowCount - 1)
        val c1 = r.c1.coerceAtMost(table.colCount - 1)
        if (l1 < r.l0 || c1 < r.c0) return TableData(rows = emptyList(), headerRow = false)
        val lignes = (r.l0..l1).map { l -> (r.c0..c1).map { c -> table.rows[l].getOrElse(c) { "" } } }
        val portions = buildMap {
            for (l in r.l0..l1) for (c in r.c0..c1) {
                val s = table.spansAt(l, c)
                if (s.isNotEmpty()) put(TableData.cellKey(l - r.l0, c - r.c0), s)
            }
        }
        val images = buildMap {
            for (l in r.l0..l1) for (c in r.c0..c1) {
                val i = table.imagesAt(l, c)
                if (i.isNotEmpty()) put(TableData.cellKey(l - r.l0, c - r.c0), i)
            }
        }
        return TableData(rows = lignes, headerRow = table.headerRow && r.l0 == 0, cellSpans = portions, cellImages = images)
    }

    /**
     * Dernières cellules copiées depuis 36Note sur ce téléphone, **avec leurs images** (D-064).
     *
     * Le presse-papiers du système ne transporte que du texte et du HTML ; les images d'une
     * cellule ne peuvent pas y voyager. On garde donc ici, le temps de la session, le tableau
     * copié : si le texte collé est exactement celui de cette copie, le collage reprend aussi
     * mises en forme et images ([collerTableau]). Sinon, c'est un collage de texte ordinaire.
     */
    @Volatile var derniereCopie: TableData? = null
        private set

    @Volatile private var protegee = false

    /** Retient des cellules copiées ; [protegee] si elles viennent d'une note protégée. */
    fun retenir(copie: TableData, protegee: Boolean) {
        this.protegee = protegee
        derniereCopie = copie
    }

    /** Un coffre se ferme : ce qui en vient, avec la clé de ses images, ne doit pas lui survivre. */
    fun oublierLesProtegees() {
        if (protegee) derniereCopie = null
    }

    /** Les cellules gardées par [derniereCopie], si [texte] est bien ce qui avait été copié. */
    fun copieCorrespondant(texte: String?): TableData? {
        val copie = derniereCopie ?: return null
        val normalise = texte?.replace("\r\n", "\n")?.trimEnd('\n') ?: return null
        return copie.takeIf { versTexte(it).trimEnd('\n') == normalise }
    }

    /**
     * Texte tabulé, à la façon d'Excel : une cellule contenant une tabulation, un retour à la
     * ligne ou un guillemet est entourée de guillemets, ses guillemets doublés.
     */
    fun versTexte(table: TableData): String = table.rows.joinToString("\n") { ligne ->
        ligne.joinToString("\t") { cellule ->
            if (cellule.any { it == '\t' || it == '\n' || it == '"' }) "\"" + cellule.replace("\"", "\"\"") + "\"" else cellule
        }
    }

    /**
     * `<table>` HTML. [couleur] donne la teinte CSS d'un index de la palette. La mise en forme
     * retenue pour une cellule est celle qui couvre tout son texte (une cellule entièrement en
     * gras ou en rouge) : un tableau collé ailleurs n'a pas besoin de plus.
     */
    fun versHtml(table: TableData, couleur: (Int) -> String): String = buildString {
        append("<table border=\"1\" style=\"border-collapse:collapse\">")
        table.rows.forEachIndexed { l, ligne ->
            append("<tr>")
            ligne.forEachIndexed { c, texte ->
                val entiere = table.spansAt(l, c).filter { it.start <= 0 && it.end >= texte.length && texte.isNotEmpty() }
                val teinte = entiere.firstNotNullOfOrNull { it.colorIndex }
                append(if (table.headerRow && l == 0) "<th" else "<td")
                if (teinte != null) append(" style=\"color:").append(couleur(teinte)).append('"')
                append('>')
                var contenu = echapper(texte).replace("\n", "<br>")
                if (entiere.any { it.bold }) contenu = "<b>$contenu</b>"
                if (entiere.any { it.italic }) contenu = "<i>$contenu</i>"
                if (entiere.any { it.underline }) contenu = "<u>$contenu</u>"
                if (entiere.any { it.strike }) contenu = "<s>$contenu</s>"
                append(contenu)
                append(if (table.headerRow && l == 0) "</th>" else "</td>")
            }
            append("</tr>")
        }
        append("</table>")
    }

    private fun echapper(texte: String): String =
        texte.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")

    /**
     * Relit un texte tabulé (copié dans 36Note, Excel, LibreOffice…). Rend `null` si ce n'est
     * pas un tableau : pas de tabulation, ou une seule cellule. Lignes complétées à la même largeur.
     */
    fun depuisTexte(brut: String): List<List<String>>? {
        val texte = brut.replace("\r\n", "\n").replace('\r', '\n').trimEnd('\n')
        if ('\t' !in texte) return null
        val lignes = mutableListOf<List<String>>()
        var ligne = mutableListOf<String>()
        val champ = StringBuilder()
        var guillemets = false
        var i = 0
        while (i < texte.length) {
            val car = texte[i]
            when {
                guillemets && car == '"' && texte.getOrNull(i + 1) == '"' -> { champ.append('"'); i++ }
                guillemets && car == '"' -> guillemets = false
                guillemets -> champ.append(car)
                car == '"' && champ.isEmpty() -> guillemets = true
                car == '\t' -> { ligne += champ.toString(); champ.clear() }
                car == '\n' -> { ligne += champ.toString(); champ.clear(); lignes += ligne; ligne = mutableListOf() }
                else -> champ.append(car)
            }
            i++
        }
        ligne += champ.toString()
        lignes += ligne
        val largeur = lignes.maxOf { it.size }
        if (lignes.size * largeur < 2) return null
        return lignes.map { l -> List(largeur) { c -> l.getOrElse(c) { "" } } }
    }

    /**
     * Colle [grille] à partir de la cellule ([ligne], [colonne]) : chaque cellule source dans sa
     * propre case, le tableau s'agrandissant s'il le faut. La mise en forme des cases écrasées
     * est retirée (elle décrivait l'ancien texte).
     */
    fun coller(table: TableData, ligne: Int, colonne: Int, grille: List<List<String>>): TableData {
        if (grille.isEmpty()) return table
        val largeur = grille.maxOf { it.size }
        val colonnes = maxOf(table.colCount, colonne + largeur)
        val lignes = table.rows.map { l -> MutableList(colonnes) { c -> l.getOrElse(c) { "" } } }.toMutableList()
        while (lignes.size < ligne + grille.size) lignes += MutableList(colonnes) { "" }
        val portions = table.cellSpans.toMutableMap()
        grille.forEachIndexed { r, cellules ->
            cellules.forEachIndexed { c, texte ->
                lignes[ligne + r][colonne + c] = texte
                portions.remove(TableData.cellKey(ligne + r, colonne + c))
            }
        }
        return table.copy(rows = lignes, cellSpans = portions)
    }

    /**
     * Colle les cellules de [source] (texte, mises en forme et images) à partir de ([ligne],
     * [colonne]), le tableau s'agrandissant s'il le faut. Les cases écrasées prennent le contenu
     * de la source, images comprises : leurs anciennes images sont rendues par [remplacees], pour
     * que l'appelant sache quels fichiers ne sont plus cités. [source] doit déjà porter des
     * **copies** des images (voir [extraire]).
     */
    fun collerTableau(table: TableData, ligne: Int, colonne: Int, source: TableData): Pair<TableData, List<ImageRef>> {
        if (source.rows.isEmpty()) return table to emptyList()
        var resultat = coller(table, ligne, colonne, source.rows)
        val remplacees = mutableListOf<ImageRef>()
        source.rows.forEachIndexed { r, cellules ->
            cellules.indices.forEach { c ->
                val l = ligne + r
                val k = colonne + c
                remplacees += resultat.imagesAt(l, k)
                resultat = resultat.setCellSpans(l, k, source.spansAt(r, c)).setCellImages(l, k, source.imagesAt(r, c))
            }
        }
        return resultat to remplacees
    }

    /** Un nouveau tableau fait d'une grille collée dans un paragraphe. */
    fun nouveauTableau(grille: List<List<String>>): TableData = TableData(rows = grille, headerRow = false)
}
