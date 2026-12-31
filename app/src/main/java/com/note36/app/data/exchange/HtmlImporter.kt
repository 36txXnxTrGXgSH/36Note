package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ParsedNote
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import com.note36.app.data.TextStyles

/**
 * Conversion d'une page HTML (ou d'un fichier `.mht` exporté par OneNote) en blocs 36Note :
 * titres, paragraphes, listes à puces, listes numérotées et tableaux.
 *
 * L'analyse volontairement tolérante : les pages produites par OneNote, Word ou un navigateur
 * contiennent beaucoup de balises de mise en forme que l'on traverse sans s'y arrêter.
 */
object HtmlImporter {

    /** Tableau mis en attente lorsqu'un autre tableau s'ouvre à l'intérieur, et sa cellule en cours. */
    private data class PendingTable(
        val rows: List<List<String>>, val cells: List<String>, val inCell: Boolean, val text: String
    )

    /** Balise repérée par le balayage : nom, fermante ou non, et bornes dans le document. */
    private data class Tag(val name: String, val closing: Boolean, val start: Int, val end: Int)

    /**
     * Repère la balise suivante à partir de [from].
     *
     * Un balayage manuel plutôt qu'une expression régulière : les pages réelles contiennent
     * des attributs avec des « > » entre guillemets et parfois des balises jamais refermées,
     * qui font exploser (voire déborder la pile) un moteur d'expressions régulières.
     */
    private fun nextTag(source: String, from: Int): Tag? {
        var index = source.indexOf('<', from)
        while (index >= 0 && index < source.length - 1) {
            var cursor = index + 1
            val closing = source[cursor] == '/'
            if (closing) cursor++

            val nameStart = cursor
            while (cursor < source.length && (source[cursor].isLetterOrDigit())) cursor++
            val name = source.substring(nameStart, cursor)

            if (name.isEmpty() || !source[nameStart].isLetter()) {
                index = source.indexOf('<', index + 1)
                continue
            }

            // Fin de la balise, en traversant les valeurs d'attributs entre guillemets
            var quote: Char? = null
            while (cursor < source.length) {
                val char = source[cursor]
                when {
                    quote != null -> if (char == quote) quote = null
                    char == '"' || char == '\'' -> quote = char
                    char == '>' -> return Tag(name.lowercase(), closing, index, cursor + 1)
                    char == '<' -> {
                        // Balise jamais refermée : on la considère terminée ici
                        return Tag(name.lowercase(), closing, index, cursor)
                    }
                }
                cursor++
            }
            return Tag(name.lowercase(), closing, index, source.length)
        }
        return null
    }

    /*
     * Menu « Styles » (1.27, D-061, comme le collage du PC) : `<code>`, `<kbd>`, `<samp>` →
     * code en ligne ; `<tt>` ou une police à chasse fixe → machine à écrire ;
     * `text-transform:uppercase` → majuscules ; `<pre>` → bloc de code (blancs gardés) ;
     * `class="lead"` → chapeau.
     *
     * Pendant la lecture, ces styles sont des **marques** (caractères privés, jamais dans un
     * texte réel) glissées dans le texte : elles traversent sans dommage le nettoyage des blancs,
     * puis [extraire] les retire et en fait des portions.
     */
    private const val OUVRE_CODE = '\uE036'
    private const val FERME_CODE = '\uE037'
    private const val OUVRE_MONO = '\uE038'
    private const val FERME_MONO = '\uE039'
    private const val OUVRE_MAJ = '\uE03A'
    private const val FERME_MAJ = '\uE03B'
    private val MARQUES = setOf(OUVRE_CODE, FERME_CODE, OUVRE_MONO, FERME_MONO, OUVRE_MAJ, FERME_MAJ)

    /** Texte sans ses marques, et ses portions ; [sansCode] : dans un bloc de code, le code va de soi. */
    internal fun extraire(brut: String, sansCode: Boolean = false): Pair<String, List<StyleSpan>> {
        if (brut.none { it in MARQUES }) return brut to emptyList()
        val texte = StringBuilder()
        val portions = mutableListOf<StyleSpan>()
        var code = 0
        var mono = 0
        var maj = 0
        brut.forEach { c ->
            when (c) {
                OUVRE_CODE -> code++
                FERME_CODE -> code = maxOf(0, code - 1)
                OUVRE_MONO -> mono++
                FERME_MONO -> mono = maxOf(0, mono - 1)
                OUVRE_MAJ -> maj++
                FERME_MAJ -> maj = maxOf(0, maj - 1)
                else -> {
                    val enCode = code > 0 && !sansCode
                    val enMono = mono > 0 && !sansCode && !enCode
                    if (enCode || enMono || maj > 0) {
                        portions += StyleSpan(texte.length, texte.length + 1, code = enCode, mono = enMono, majuscules = maj > 0)
                    }
                    texte.append(c)
                }
            }
        }
        // Les marques n'entourent pas les blancs de bord : le texte rogné garde ses portions.
        val sortie = texte.toString()
        return sortie to TextStyles.normalize(portions)
    }

    /** Valeur d'un attribut dans le texte d'une balise ([source] de [debut] à [fin]). */
    private fun attribut(source: String, debut: Int, fin: Int, nom: String): String? {
        val balise = source.substring(debut, fin)
        val motif = Regex("\\b" + nom + "\\s*=\\s*(\"([^\"]*)\"|'([^']*)'|([^\\s>]+))", RegexOption.IGNORE_CASE)
        val m = motif.find(balise) ?: return null
        return m.groupValues.drop(2).firstOrNull { it.isNotEmpty() } ?: ""
    }

    /** Texte et portions d'un morceau lu, rogné comme le texte l'était avant les styles. */
    private fun rogner(brut: String): Pair<String, List<StyleSpan>> {
        val (texte, portions) = extraire(brut)
        val propre = texte.trim()
        return propre to TextStyles.remap(portions, texte, propre)
    }

    fun parse(rawSource: String): ParsedNote {
        val source = prepare(rawSource)

        val blocks = mutableListOf<Block>()
        var title: String? = null

        val buffer = StringBuilder()
        val listStack = ArrayDeque<BlockType>()
        val listItems = mutableListOf<String>()
        val tableRows = mutableListOf<List<String>>()
        val rowCells = mutableListOf<String>()
        val tableStack = ArrayDeque<PendingTable>()
        var inTable = false
        var inCell = false
        // Le tableau en cours en contenait un autre : s'il est vide, il ne servait qu'à la mise en page.
        var sertDeCadre = false
        var headingOpen = false
        // Menu « Styles » (1.27) : `<pre>` ouvert, paragraphe `lead`, balises de style ouvertes
        // (nom et marques à refermer).
        var dansPre = false
        var chapeau = false
        val enLigne = ArrayDeque<Pair<String, String>>()

        fun takeBuffer(): String {
            val value = buffer.toString()
                .replace(Regex("[ \\t]*\\n[ \\t]*"), "\n")
                .trim()
            buffer.setLength(0)
            return value
        }

        fun flushParagraph() {
            val (text, portions) = rogner(takeBuffer())
            if (text.isNotBlank()) {
                blocks += Block(type = BlockType.TEXT, text = text, spans = portions, style = if (chapeau) Block.STYLE_CHAPEAU else null)
            }
            chapeau = false
        }

        fun flushListItem() {
            val text = takeBuffer()
            if (rogner(text).first.isNotBlank()) listItems += text
        }

        fun flushCell() {
            if (!inCell) {
                // Hors tableau, le texte en cours n'appartient à aucune cellule : on le garde.
                if (inTable) buffer.setLength(0)
                return
            }
            rowCells += takeBuffer()
            inCell = false
        }

        // Le type doit être lu AVANT de dépiler la liste courante, sinon tout devient des puces.
        fun emitList(type: BlockType) {
            if (listItems.isNotEmpty()) {
                val texte = StringBuilder()
                val portions = mutableListOf<StyleSpan>()
                listItems.forEachIndexed { k, brut ->
                    if (k > 0) texte.append('\n')
                    val (ligne, p) = rogner(brut)
                    val decalage = texte.length
                    p.forEach { portions += it.copy(start = it.start + decalage, end = it.end + decalage) }
                    texte.append(ligne)
                }
                blocks += Block(type = type, text = texte.toString(), spans = TextStyles.normalize(portions))
                listItems.clear()
            }
        }

        fun emitTable() {
            if (tableRows.isNotEmpty() && !(sertDeCadre && tableRows.all { row -> row.all { it.isBlank() } })) {
                val width = tableRows.maxOf { it.size }.coerceAtLeast(1)
                val normalized = tableRows.map { row -> row + List(width - row.size) { "" } }
                // Les cellules perdent leurs marques ; leurs styles deviennent des portions.
                val cellSpans = mutableMapOf<String, List<StyleSpan>>()
                val rows = normalized.mapIndexed { r, row ->
                    row.mapIndexed { c, brut ->
                        val (texte, portions) = rogner(brut)
                        if (portions.isNotEmpty()) cellSpans[TableData.cellKey(r, c)] = portions
                        texte
                    }
                }
                blocks += Block(
                    type = BlockType.TABLE,
                    table = TableData(rows = rows, headerRow = normalized.size > 1, cellSpans = cellSpans)
                )
                tableRows.clear()
            }
        }

        fun appendText(raw: String) {
            if (raw.isEmpty()) return
            // Dans un `<pre>`, les blancs et les sauts de ligne sont gardés tels quels.
            if (dansPre) {
                buffer.append(HtmlSupport.decodeEntities(raw).replace("\r\n", "\n").replace(MARQUES_REGEX, ""))
                return
            }
            val text = HtmlSupport.decodeEntities(raw).replace(Regex("\\s+"), " ").replace(MARQUES_REGEX, "")
            if (text.isBlank() && buffer.isEmpty()) return
            buffer.append(text)
        }

        var cursor = 0
        while (true) {
            val found = nextTag(source, cursor) ?: break
            appendText(source.substring(cursor, found.start))
            cursor = found.end

            val closing = found.closing
            // Styles en ligne (1.27) : une marque ouvrante, refermée par la balise fermante.
            if (found.name in BALISES_STYLE) {
                if (closing) {
                    val i = enLigne.indexOfLast { it.first == found.name }
                    if (i >= 0) {
                        buffer.append(enLigne[i].second)
                        while (enLigne.size > i) enLigne.removeLast()
                    }
                } else if (!source.substring(found.start, found.end).trimEnd('>').endsWith("/")) {
                    val css = attribut(source, found.start, found.end, "style").orEmpty().lowercase()
                    val ouvre = StringBuilder()
                    val ferme = StringBuilder()
                    fun marque(o: Char, f: Char) { ouvre.append(o); ferme.insert(0, f) }
                    when (found.name) {
                        "code", "kbd", "samp" -> marque(OUVRE_CODE, FERME_CODE)
                        "tt" -> marque(OUVRE_MONO, FERME_MONO)
                    }
                    if (Regex("font-family\\s*:[^;]*(mono|courier|consolas|menlo|hack)").containsMatchIn(css)) marque(OUVRE_MONO, FERME_MONO)
                    if (Regex("text-transform\\s*:\\s*uppercase").containsMatchIn(css)) marque(OUVRE_MAJ, FERME_MAJ)
                    if (!dansPre) buffer.append(ouvre)
                    enLigne.addLast(found.name to (if (dansPre) "" else ferme.toString()))
                }
                continue
            }
            when (val tag = found.name) {
                "br" -> buffer.append("\n")

                // Bloc de code : ses lignes à la lettre, sans le saut de ligne qui suit `<pre>`.
                "pre" -> if (closing) {
                    if (dansPre) {
                        dansPre = false
                        val brut = buffer.toString().removePrefix("\n").removeSuffix("\n")
                        buffer.setLength(0)
                        if (brut.isNotBlank()) blocks += Block(type = BlockType.TEXT, text = brut, style = Block.STYLE_CODE)
                    }
                } else if (!inTable && listStack.isEmpty() && !headingOpen) {
                    flushParagraph()
                    dansPre = true
                }

                "ul", "ol" -> if (closing) {
                    flushListItem()
                    val closedType = listStack.lastOrNull() ?: BlockType.BULLET
                    if (listStack.isNotEmpty()) listStack.removeLast()
                    if (listStack.isEmpty()) emitList(closedType)
                } else {
                    if (listStack.isEmpty()) flushParagraph()
                    listStack.addLast(if (tag == "ol") BlockType.NUMBERED else BlockType.BULLET)
                }

                "li" -> flushListItem()

                // Les pages OneNote imbriquent des tableaux pour la mise en page : on empile
                // le tableau en cours pour ne pas perdre ses lignes déjà collectées.
                "table" -> if (closing) {
                    flushCell()
                    if (rowCells.isNotEmpty()) {
                        tableRows += rowCells.toList()
                        rowCells.clear()
                    }
                    emitTable()
                    tableRows.clear()
                    rowCells.clear()
                    val previous = tableStack.removeLastOrNull()
                    if (previous != null) {
                        tableRows.addAll(previous.rows)
                        rowCells.addAll(previous.cells)
                        // La cellule qui le contenait reprend, avec le texte déjà lu
                        inCell = previous.inCell
                        if (previous.inCell && previous.text.isNotBlank()) buffer.append(previous.text).append("\n")
                    }
                    sertDeCadre = previous != null
                    inTable = previous != null
                } else {
                    if (inTable) {
                        tableStack.addLast(PendingTable(tableRows.toList(), rowCells.toList(), inCell, takeBuffer()))
                        inCell = false
                    } else {
                        flushParagraph()
                    }
                    inTable = true
                    sertDeCadre = false
                    tableRows.clear()
                    rowCells.clear()
                }

                "tr" -> {
                    flushCell()
                    if (closing) {
                        if (rowCells.isNotEmpty()) tableRows += rowCells.toList()
                        rowCells.clear()
                    } else {
                        rowCells.clear()
                    }
                }

                "td", "th" -> if (closing) {
                    flushCell()
                } else {
                    buffer.setLength(0)
                    inCell = true
                }

                "h1", "h2", "h3", "h4", "h5", "h6" -> if (closing) {
                    val text = extraire(takeBuffer()).first.trim()
                    headingOpen = false
                    if (text.isNotBlank()) {
                        if (title == null && blocks.isEmpty()) title = text
                        else blocks += Block(type = BlockType.TEXT, text = text)
                    }
                } else {
                    if (!inTable && listStack.isEmpty()) flushParagraph() else buffer.append("\n")
                    headingOpen = true
                }

                "p", "div", "blockquote", "section", "article" ->
                    when {
                        dansPre -> if (closing) buffer.append("\n")
                        inCell || listStack.isNotEmpty() || headingOpen -> if (closing) buffer.append("\n")
                        closing -> flushParagraph()
                        else -> {
                            flushParagraph()
                            // Chapeau (1.27) : un paragraphe de classe `lead`.
                            chapeau = attribut(source, found.start, found.end, "class")
                                ?.split(Regex("\\s+"))?.any { it.equals("lead", ignoreCase = true) } == true
                        }
                    }

                "title" -> if (closing) {
                    val text = extraire(takeBuffer()).first.trim()
                    if (title == null && text.isNotBlank()) title = text
                } else {
                    buffer.setLength(0)
                }

                else -> Unit // balises de mise en forme : on garde uniquement le texte
            }
        }
        appendText(source.substring(cursor))
        if (dansPre) {
            // `<pre>` jamais refermé : il s'arrête à la fin du document.
            val brut = buffer.toString().removePrefix("\n").removeSuffix("\n")
            buffer.setLength(0)
            if (brut.isNotBlank()) blocks += Block(type = BlockType.TEXT, text = brut, style = Block.STYLE_CODE)
        }

        // Un texte final hors liste ne doit pas devenir une puce
        if (listStack.isNotEmpty() || listItems.isNotEmpty()) {
            flushListItem()
            emitList(listStack.lastOrNull() ?: BlockType.BULLET)
        }
        flushCell()
        if (rowCells.isNotEmpty()) tableRows += rowCells.toList()
        emitTable()
        flushParagraph()

        return ParsedNote(
            title = title,
            blocks = blocks.filter { it.type != BlockType.TEXT || it.text.isNotBlank() }
        )
    }

    /** Balises qui portent un style en ligne (ou peuvent en porter un, par leur `style`). */
    private val BALISES_STYLE = setOf("code", "kbd", "samp", "tt", "span", "font")

    /** Les marques, retirées d'un texte venu du document (elles n'y ont rien à faire). */
    private val MARQUES_REGEX = Regex("[\\uE036-\\uE03B]")

    private fun prepare(rawSource: String): String {
        var source = rawSource
        val lower = source.take(4000).lowercase()
        if (lower.contains("mime-version:") || lower.contains("content-type: text/html")) {
            source = HtmlSupport.extractFromMht(source)
        }
        val stripped = source
            .let { stripSections(it, "<!--", "-->") }
            .let { stripSections(it, "<script", "</script>") }
            .let { stripSections(it, "<style", "</style>") }
            .let { stripSections(it, "<head", "</head>") }

        val bodyStart = stripped.indexOf("<body", ignoreCase = true)
        if (bodyStart < 0) return stripped
        val bodyContent = stripped.indexOf('>', bodyStart)
        if (bodyContent < 0) return stripped
        val bodyEnd = stripped.indexOf("</body", ignoreCase = true, startIndex = bodyContent)
        return if (bodyEnd < 0) stripped.substring(bodyContent + 1)
        else stripped.substring(bodyContent + 1, bodyEnd)
    }

    /**
     * Retire les sections délimitées, sans expression régulière : une balise ouvrante jamais
     * refermée ferait exploser le temps de calcul d'un moteur d'expressions régulières.
     */
    private fun stripSections(source: String, open: String, close: String): String {
        var index = source.indexOf(open, ignoreCase = true)
        if (index < 0) return source

        val builder = StringBuilder(source.length)
        var cursor = 0
        while (index >= 0) {
            val end = source.indexOf(close, startIndex = index + open.length, ignoreCase = true)
            if (end < 0) break // balise non refermée : on garde le reste tel quel
            builder.append(source, cursor, index)
            cursor = end + close.length
            index = source.indexOf(open, startIndex = cursor, ignoreCase = true)
        }
        builder.append(source, cursor, source.length)
        return builder.toString()
    }
}
