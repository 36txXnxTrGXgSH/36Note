package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ParsedNote
import com.note36.app.data.TableData

/**
 * Conversion d'un texte Markdown (ou d'un texte brut copié depuis une autre application)
 * en blocs 36Note : paragraphes, listes à puces, listes numérotées et tableaux.
 */
object MarkdownImporter {

    private val bulletRegex = Regex("^\\s*([-*•·])\\s+(.*)$")
    private val numberedRegex = Regex("^\\s*\\d+[.)]\\s+(.*)$")
    private val separatorRegex = Regex("^\\s*\\|?[\\s:|-]*-[\\s:|-]*\\|?\\s*$")

    /** Sépare les cellules sur les « | » non échappés. */
    private val cellSplitRegex = Regex("(?<!\\\\)\\|")

    /** Ligne de signature ajoutée par l'export Markdown de 36Note. */
    private val signatureRegex = Regex("^_36Note\\s+—.*_$")

    fun parse(source: String): ParsedNote {
        val lines = source.replace("\r\n", "\n").replace("\r", "\n").split("\n")
        val blocks = mutableListOf<Block>()
        var title: String? = null

        val paragraph = mutableListOf<String>()
        val bullets = mutableListOf<String>()
        val numbers = mutableListOf<String>()
        val tableRows = mutableListOf<List<String>>()

        fun flushParagraph() {
            if (paragraph.isNotEmpty()) {
                blocks += Block(type = BlockType.TEXT, text = paragraph.joinToString("\n").trim())
                paragraph.clear()
            }
        }

        fun flushBullets() {
            if (bullets.isNotEmpty()) {
                blocks += Block(type = BlockType.BULLET, text = bullets.joinToString("\n"))
                bullets.clear()
            }
        }

        fun flushNumbers() {
            if (numbers.isNotEmpty()) {
                blocks += Block(type = BlockType.NUMBERED, text = numbers.joinToString("\n"))
                numbers.clear()
            }
        }

        fun flushTable() {
            if (tableRows.isNotEmpty()) {
                val width = tableRows.maxOf { it.size }
                val normalized = tableRows.map { row -> row + List(width - row.size) { "" } }
                blocks += Block(
                    type = BlockType.TABLE,
                    table = TableData(rows = normalized, headerRow = normalized.size > 1)
                )
                tableRows.clear()
            }
        }

        fun flushAll() {
            flushParagraph()
            flushBullets()
            flushNumbers()
            flushTable()
        }

        lines.forEachIndexed { index, rawLine ->
            val line = rawLine.trimEnd()
            when {
                line.isBlank() -> flushAll()

                // Signature ajoutée par notre propre export : on ne la réimporte pas
                blocks.isEmpty() && signatureRegex.matches(line.trim()) -> flushAll()

                // Titre principal : premier "# ..." rencontré en tête de document
                title == null && blocks.isEmpty() && line.trimStart().startsWith("# ") -> {
                    flushAll()
                    title = line.trimStart().removePrefix("# ").trim()
                }

                line.trimStart().startsWith("|") && line.contains('|') -> {
                    flushParagraph()
                    flushBullets()
                    flushNumbers()
                    if (!separatorRegex.matches(line)) {
                        tableRows += line.trim()
                            .removePrefix("|")
                            .removeSuffix("|")
                            .split(cellSplitRegex)
                            .map { it.trim().replace("\\|", "|") }
                    }
                }

                bulletRegex.matches(line) -> {
                    flushParagraph()
                    flushNumbers()
                    flushTable()
                    bullets += bulletRegex.find(line)?.groupValues?.get(2).orEmpty()
                }

                numberedRegex.matches(line) -> {
                    flushParagraph()
                    flushBullets()
                    flushTable()
                    numbers += numberedRegex.find(line)?.groupValues?.get(1).orEmpty()
                }

                else -> {
                    flushBullets()
                    flushNumbers()
                    flushTable()
                    // Sous-titres Markdown et emphase : on garde le texte, sans les marqueurs
                    val cleaned = Regex("^#{1,6}\\s+").replace(line.trimStart(), "")
                        .replace("**", "")
                        .replace("__", "")
                    paragraph += cleaned
                    if (index == lines.lastIndex) flushParagraph()
                }
            }
        }
        flushAll()

        return ParsedNote(title = title, blocks = blocks.filter { it.type != BlockType.TEXT || it.text.isNotBlank() })
    }
}
