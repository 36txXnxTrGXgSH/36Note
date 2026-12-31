package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ParsedNote
import com.note36.app.data.TableData
import java.io.ByteArrayInputStream
import java.util.zip.ZipInputStream

/**
 * Lecture d'un document Word `.docx` — c'est le format que produit
 * « OneNote → Fichier → Exporter → Document Word », et celui de la plupart des traitements de texte.
 *
 * On extrait le texte, les listes (à puces ou numérotées) et les tableaux depuis
 * `word/document.xml`, en s'appuyant sur `word/numbering.xml` pour distinguer les deux types de listes.
 */
object DocxImporter {

    private val elementStartRegex = Regex("<w:(tbl|p)[ >/]")
    private val textRunRegex = Regex("<w:t(?:\\s[^>]*)?>([\\s\\S]*?)</w:t>")
    private val breakRegex = Regex("<w:br\\s*/?>")
    private val numIdRegex = Regex("<w:numId\\s+w:val=\"(\\d+)\"")
    private val styleRegex = Regex("<w:pStyle\\s+w:val=\"([^\"]+)\"")
    /**
     * Découpe le corps du document en paragraphes et tableaux de premier niveau.
     * Un balayage avec compteur de profondeur est nécessaire : Word imbrique des tableaux,
     * et une expression régulière s'arrêterait à la première balise fermante rencontrée.
     */
    private fun topLevelElements(xml: String): List<String> {
        val result = mutableListOf<String>()
        var cursor = 0
        while (cursor < xml.length) {
            val start = elementStartRegex.find(xml, cursor) ?: break
            val name = start.groupValues[1]
            val openTagEnd = xml.indexOf('>', start.range.first)
            if (openTagEnd < 0) break

            // Balise auto-fermante, ex. <w:p w:rsidR="00A"/> : élément vide, on l'ignore.
            if (xml[openTagEnd - 1] == '/') {
                cursor = openTagEnd + 1
                continue
            }

            val end = findMatchingEnd(xml, openTagEnd + 1, name)
            if (end < 0) break
            result += xml.substring(start.range.first, end)
            cursor = end
        }
        return result
    }

    /**
     * Position d'une balise ouvrante `<w:name`, en ignorant les balises voisines dont le nom
     * commence pareil (`<w:pPr` ne doit pas être confondu avec `<w:p`).
     */
    private fun indexOfOpenTag(xml: String, name: String, from: Int): Int {
        val prefix = "<w:$name"
        var index = xml.indexOf(prefix, from)
        while (index >= 0) {
            val next = xml.getOrNull(index + prefix.length)
            if (next == null || next == ' ' || next == '>' || next == '/' ||
                next == '\n' || next == '\r' || next == '\t'
            ) {
                return index
            }
            index = xml.indexOf(prefix, index + 1)
        }
        return -1
    }

    /** Retourne l'index situé juste après la balise fermante correspondante. */
    private fun findMatchingEnd(xml: String, from: Int, name: String): Int {
        val closeTag = "</w:$name>"
        var depth = 1
        var cursor = from
        while (cursor < xml.length) {
            val nextClose = xml.indexOf(closeTag, cursor)
            if (nextClose < 0) return -1

            // Une balise auto-fermante n'ouvre pas de niveau supplémentaire
            var nextOpen = indexOfOpenTag(xml, name, cursor)
            while (nextOpen in 0 until nextClose) {
                val tagEnd = xml.indexOf('>', nextOpen)
                if (tagEnd < 0) break
                if (xml[tagEnd - 1] != '/') depth++
                nextOpen = indexOfOpenTag(xml, name, tagEnd + 1)
            }

            depth--
            if (depth == 0) return nextClose + closeTag.length
            cursor = nextClose + closeTag.length
        }
        return -1
    }

    private fun childElements(xml: String, name: String): List<String> {
        val result = mutableListOf<String>()
        var cursor = 0
        while (cursor < xml.length) {
            val start = indexOfOpenTag(xml, name, cursor)
            if (start < 0) break
            val openTagEnd = xml.indexOf('>', start)
            if (openTagEnd < 0) break
            if (xml[openTagEnd - 1] == '/') {
                cursor = openTagEnd + 1
                continue
            }
            val end = findMatchingEnd(xml, openTagEnd + 1, name)
            if (end < 0) break
            result += xml.substring(start, end)
            cursor = end
        }
        return result
    }

    fun isDocx(bytes: ByteArray): Boolean =
        bytes.size > 4 && bytes[0] == 'P'.code.toByte() && bytes[1] == 'K'.code.toByte() &&
            bytes[2] == 3.toByte() && bytes[3] == 4.toByte()

    fun parse(bytes: ByteArray, fallbackTitle: String? = null): ParsedNote? {
        val entries = readZip(bytes, setOf("word/document.xml", "word/numbering.xml"))
        val document = entries["word/document.xml"] ?: return null
        val numbering = entries["word/numbering.xml"].orEmpty()
        val listFormats = parseNumbering(numbering)

        val blocks = mutableListOf<Block>()
        var title: String? = null

        var pendingListType: BlockType? = null
        val pendingItems = mutableListOf<String>()

        fun flushList() {
            if (pendingItems.isNotEmpty() && pendingListType != null) {
                blocks += Block(type = pendingListType!!, text = pendingItems.joinToString("\n"))
            }
            pendingItems.clear()
            pendingListType = null
        }

        topLevelElements(body(document)).forEach { chunk ->
            if (chunk.startsWith("<w:tbl")) {
                flushList()
                val rows = childElements(chunk, "tr").map { row ->
                    childElements(row, "tc").map { cell -> texteDeCellule(cell) }
                }.filter { it.isNotEmpty() }
                if (rows.isNotEmpty()) {
                    val width = rows.maxOf { it.size }
                    blocks += Block(
                        type = BlockType.TABLE,
                        table = TableData(
                            rows = rows.map { row -> row + List(width - row.size) { "" } },
                            headerRow = rows.size > 1
                        )
                    )
                }
                return@forEach
            }

            val text = extractText(chunk)
            val style = styleRegex.find(chunk)?.groupValues?.get(1).orEmpty()
            // numId="0" signifie « pas de liste » : Word l'emploie pour annuler un style hérité.
            val numId = numIdRegex.find(chunk)?.groupValues?.get(1)?.takeIf { it != "0" }

            when {
                text.isBlank() -> flushList()

                numId != null -> {
                    val type = listFormats[numId] ?: BlockType.BULLET
                    if (pendingListType != null && pendingListType != type) flushList()
                    pendingListType = type
                    pendingItems += text
                }

                else -> {
                    flushList()
                    val isTitle = style.equals("Title", ignoreCase = true) ||
                        style.equals("Heading1", ignoreCase = true)
                    if (isTitle && title == null && blocks.isEmpty()) title = text
                    else blocks += Block(type = BlockType.TEXT, text = text)
                }
            }
        }
        flushList()

        if (blocks.isEmpty() && title == null) return null
        return ParsedNote(title = title ?: fallbackTitle, blocks = blocks)
    }

    // ------------------------------------------------------------------ interne

    private fun readZip(bytes: ByteArray, wanted: Set<String>): Map<String, String> {
        val result = mutableMapOf<String, String>()
        runCatching {
            ZipInputStream(ByteArrayInputStream(bytes)).use { zip ->
                var visited = 0
                var entry = zip.nextEntry
                // Une archive piégée peut annoncer des dizaines de milliers d'entrées :
                // on cesse de la parcourir bien avant de perdre du temps pour rien.
                while (entry != null && visited < MAX_ENTRIES) {
                    visited++
                    if (entry.name in wanted) {
                        result[entry.name] = readEntry(zip)
                        if (result.keys.containsAll(wanted)) return@use
                    }
                    zip.closeEntry()
                    entry = zip.nextEntry
                }
            }
        }
        return result
    }

    /**
     * Lit une entrée en réservant la mémoire au fur et à mesure et en s'arrêtant au plafond :
     * une archive piégée peut se décompresser en centaines de Mo.
     */
    private fun readEntry(zip: ZipInputStream): String {
        val output = java.io.ByteArrayOutputStream(DEFAULT_BUFFER_SIZE)
        val chunk = ByteArray(64 * 1024)
        while (output.size() < MAX_ENTRY_BYTES) {
            val read = zip.read(chunk, 0, minOf(chunk.size, MAX_ENTRY_BYTES - output.size()))
            if (read <= 0) break
            output.write(chunk, 0, read)
        }
        return output.toString(Charsets.UTF_8.name())
    }

    /** Contenu de `<w:body>` : évite d'analyser les en-têtes et pieds de page. */
    private fun body(document: String): String {
        val start = document.indexOf("<w:body")
        if (start < 0) return document
        val contentStart = document.indexOf('>', start)
        val end = document.indexOf("</w:body>", contentStart.coerceAtLeast(0))
        return when {
            contentStart < 0 -> document
            end < 0 -> document.substring(contentStart + 1)
            else -> document.substring(contentStart + 1, end)
        }
    }

    /** Associe chaque `numId` à un type de liste, via les définitions abstraites du document. */
    private fun parseNumbering(numbering: String): Map<String, BlockType> {
        if (numbering.isBlank()) return emptyMap()

        val abstractFormats = mutableMapOf<String, BlockType>()
        Regex("<w:abstractNum[^>]*w:abstractNumId=\"(\\d+)\"[\\s\\S]*?</w:abstractNum>")
            .findAll(numbering)
            .forEach { match ->
                val id = match.groupValues[1]
                val format = Regex("<w:numFmt\\s+w:val=\"([^\"]+)\"").find(match.value)
                    ?.groupValues?.get(1)
                    .orEmpty()
                abstractFormats[id] =
                    if (format.equals("bullet", ignoreCase = true)) BlockType.BULLET else BlockType.NUMBERED
            }

        val result = mutableMapOf<String, BlockType>()
        Regex("<w:num[^>]*w:numId=\"(\\d+)\"[\\s\\S]*?<w:abstractNumId\\s+w:val=\"(\\d+)\"")
            .findAll(numbering)
            .forEach { match ->
                val numId = match.groupValues[1]
                val abstractId = match.groupValues[2]
                result[numId] = abstractFormats[abstractId] ?: BlockType.BULLET
            }
        return result
    }

    /** Les sauts de ligne Word (`<w:br/>`) séparent des séries de `<w:t>` : on découpe dessus. */
    /** Texte d'une cellule, un paragraphe par ligne ; un tableau à l'intérieur, une ligne par rangée. */
    private fun texteDeCellule(cellule: String, niveau: Int = 0): String =
        topLevelElements(cellule).joinToString("\n") { morceau ->
            if (!morceau.startsWith("<w:tbl") || niveau == IMBRICATION_MAX) extractText(morceau)
            else childElements(morceau, "tr").joinToString("\n") { rangee ->
                childElements(rangee, "tc").joinToString("\t") { texteDeCellule(it, niveau + 1) }
            }
        }.trim()

    private const val IMBRICATION_MAX = 5

    private fun extractText(chunk: String): String =
        breakRegex.split(chunk)
            .joinToString("\n") { part ->
                textRunRegex.findAll(part).joinToString("") { it.groupValues[1] }
            }
            .let { HtmlSupport.decodeEntities(it) }
            .replace('\u00A0', ' ')
            .trim()

    /** 12 Mo de XML décompressé : largement au-delà d'une note, en deçà du risque mémoire. */
    private const val MAX_ENTRY_BYTES = 12 * 1024 * 1024

    /** Un .docx réel compte quelques dizaines d'entrées ; au-delà, l'archive est suspecte. */
    private const val MAX_ENTRIES = 2_000
}
