package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ParsedNote
import com.note36.app.data.TableData

/**
 * Conversion d'une page HTML (ou d'un fichier `.mht` exporté par OneNote) en blocs 36Note :
 * titres, paragraphes, listes à puces, listes numérotées et tableaux.
 *
 * L'analyse volontairement tolérante : les pages produites par OneNote, Word ou un navigateur
 * contiennent beaucoup de balises de mise en forme que l'on traverse sans s'y arrêter.
 */
object HtmlImporter {

    /** Tableau mis en attente lorsqu'un autre tableau s'ouvre à l'intérieur. */
    private data class PendingTable(val rows: List<List<String>>, val cells: List<String>)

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
        var headingOpen = false

        fun takeBuffer(): String {
            val value = buffer.toString()
                .replace(Regex("[ \\t]*\\n[ \\t]*"), "\n")
                .trim()
            buffer.setLength(0)
            return value
        }

        fun flushParagraph() {
            val text = takeBuffer()
            if (text.isNotBlank()) blocks += Block(type = BlockType.TEXT, text = text)
        }

        fun flushListItem() {
            val text = takeBuffer()
            if (text.isNotBlank()) listItems += text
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
                blocks += Block(type = type, text = listItems.joinToString("\n"))
                listItems.clear()
            }
        }

        fun emitTable() {
            if (tableRows.isNotEmpty()) {
                val width = tableRows.maxOf { it.size }.coerceAtLeast(1)
                val normalized = tableRows.map { row -> row + List(width - row.size) { "" } }
                blocks += Block(
                    type = BlockType.TABLE,
                    table = TableData(rows = normalized, headerRow = normalized.size > 1)
                )
                tableRows.clear()
            }
        }

        fun appendText(raw: String) {
            if (raw.isEmpty()) return
            val text = HtmlSupport.decodeEntities(raw).replace(Regex("\\s+"), " ")
            if (text.isBlank() && buffer.isEmpty()) return
            buffer.append(text)
        }

        var cursor = 0
        while (true) {
            val found = nextTag(source, cursor) ?: break
            appendText(source.substring(cursor, found.start))
            cursor = found.end

            val closing = found.closing
            when (val tag = found.name) {
                "br" -> buffer.append("\n")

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
                    }
                    inTable = previous != null
                } else {
                    if (inTable) {
                        tableStack.addLast(PendingTable(tableRows.toList(), rowCells.toList()))
                    } else {
                        flushParagraph()
                    }
                    inTable = true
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
                    val text = takeBuffer()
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
                        inCell || listStack.isNotEmpty() || headingOpen -> if (closing) buffer.append("\n")
                        closing -> flushParagraph()
                        else -> flushParagraph()
                    }

                "title" -> if (closing) {
                    val text = takeBuffer()
                    if (title == null && text.isNotBlank()) title = text
                } else {
                    buffer.setLength(0)
                }

                else -> Unit // balises de mise en forme : on garde uniquement le texte
            }
        }
        appendText(source.substring(cursor))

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
