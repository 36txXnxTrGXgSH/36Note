package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ParsedNote
import com.note36.app.data.TableData

/**
 * Import et export CSV.
 *
 * À l'import, chaque séparateur crée une colonne et chaque ligne une ligne du tableau ;
 * les guillemets protègent les valeurs contenant un séparateur ou un retour à la ligne.
 */
object CsvSupport {

    private const val DEFAULT_DELIMITER = ','

    /** Devine le séparateur employé : virgule, point-virgule ou tabulation. */
    fun detectDelimiter(source: String): Char {
        val sample = source.lineSequence().take(20).joinToString("\n")
        val candidates = listOf(',', ';', '\t')
        return candidates.maxByOrNull { candidate -> sample.count { it == candidate } }
            ?.takeIf { candidate -> sample.count { it == candidate } > 0 }
            ?: DEFAULT_DELIMITER
    }

    /** Découpe un contenu CSV en lignes de cellules. */
    fun parse(source: String, delimiter: Char = detectDelimiter(source)): List<List<String>> {
        val rows = mutableListOf<List<String>>()
        val cells = mutableListOf<String>()
        val cell = StringBuilder()
        var inQuotes = false
        var index = 0
        val text = source.replace("\r\n", "\n").replace('\r', '\n')

        fun endCell() {
            cells += cell.toString()
            cell.setLength(0)
        }

        fun endRow() {
            endCell()
            if (cells.any { it.isNotBlank() }) rows += cells.toList()
            cells.clear()
        }

        while (index < text.length) {
            val char = text[index]
            when {
                inQuotes && char == '"' && index + 1 < text.length && text[index + 1] == '"' -> {
                    cell.append('"')
                    index++
                }

                char == '"' -> inQuotes = !inQuotes
                !inQuotes && char == delimiter -> endCell()
                !inQuotes && char == '\n' -> endRow()
                else -> cell.append(char)
            }
            index++
        }
        endRow()

        if (rows.isEmpty()) return emptyList()
        val width = rows.maxOf { it.size }
        return rows.map { row -> (row + List(width - row.size) { "" }).map { it.trim() } }
    }

    /** Vrai si le contenu ressemble à un tableau CSV cohérent. */
    fun looksLikeCsv(source: String, fileName: String? = null): Boolean {
        if (fileName?.endsWith(".csv", ignoreCase = true) == true) return true
        val lines = source.lineSequence().filter { it.isNotBlank() }.take(10).toList()
        if (lines.size < 2) return false
        val delimiter = detectDelimiter(source)
        val counts = lines.map { line -> line.count { it == delimiter } }
        return counts.first() > 0 && counts.all { it == counts.first() }
    }

    fun toParsedNote(source: String, fileName: String? = null): ParsedNote? {
        val rows = parse(source)
        if (rows.isEmpty() || rows.first().size < 2) return null
        return ParsedNote(
            title = fileName,
            blocks = listOf(
                Block(
                    type = BlockType.TABLE,
                    table = TableData(rows = rows, headerRow = rows.size > 1)
                )
            )
        )
    }

    // ------------------------------------------------------------------ export

    private fun escape(value: String, delimiter: Char): String =
        if (value.contains(delimiter) || value.contains('"') || value.contains('\n')) {
            "\"" + value.replace("\"", "\"\"") + "\""
        } else {
            value
        }

    fun tableToCsv(table: TableData, delimiter: Char = DEFAULT_DELIMITER): String =
        table.rows.joinToString("\n") { row ->
            row.joinToString(delimiter.toString()) { escape(it, delimiter) }
        } + "\n"

    /** Toutes les tables d'une note, séparées par une ligne vide. */
    fun blocksToCsv(blocks: List<Block>, delimiter: Char = DEFAULT_DELIMITER): String =
        blocks.mapNotNull { it.table }
            .filter { it.rows.isNotEmpty() }
            .joinToString("\n") { tableToCsv(it, delimiter) }

    fun hasTable(blocks: List<Block>): Boolean =
        blocks.any { it.type == BlockType.TABLE && (it.table?.rows?.isNotEmpty() == true) }
}
