package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ParsedNote
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import com.note36.app.data.TextStyles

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

    /** Une ligne lue : son texte sans marques, et ses portions de code en ligne. */
    private data class Lue(val texte: String, val portions: List<StyleSpan> = emptyList())

    /**
     * Code en ligne (1.27, D-061, comme le PC) : `` `code` `` (ou ``` `` a`b `` ```) devient une
     * portion `code`, son contenu pris à la lettre ; comme CommonMark, une espace de chaque côté
     * est retirée quand il y en a des deux côtés ; une suite d'accents graves sans fermante de même
     * longueur reste écrite. [horsCode] s'applique au texte qui n'est pas du code.
     */
    internal fun codeEnLigne(ligne: String, horsCode: (String) -> String = { it }): Pair<String, List<StyleSpan>> {
        val sortie = StringBuilder()
        val portions = mutableListOf<StyleSpan>()
        val attente = StringBuilder()
        fun vider() {
            sortie.append(horsCode(attente.toString()))
            attente.setLength(0)
        }
        fun suite(i: Int): Int {
            var j = i
            while (j < ligne.length && ligne[j] == '`') j++
            return j - i
        }
        var i = 0
        while (i < ligne.length) {
            if (ligne[i] != '`') {
                attente.append(ligne[i])
                i++
                continue
            }
            val n = suite(i)
            var j = i + n
            var fermante = -1
            while (j < ligne.length) {
                if (ligne[j] != '`') { j++; continue }
                val m = suite(j)
                if (m == n) { fermante = j; break }
                j += m
            }
            if (fermante < 0) {
                attente.append("`".repeat(n))
                i += n
                continue
            }
            var contenu = ligne.substring(i + n, fermante)
            if (contenu.length >= 2 && contenu.first() == ' ' && contenu.last() == ' ' && contenu.any { it != ' ' }) {
                contenu = contenu.substring(1, contenu.length - 1)
            }
            if (contenu.isEmpty()) {
                attente.append("`".repeat(2 * n))
            } else {
                vider()
                portions += StyleSpan(sortie.length, sortie.length + contenu.length, code = true)
                sortie.append(contenu)
            }
            i = fermante + n
        }
        vider()
        return sortie.toString() to TextStyles.normalize(portions)
    }

    /** Clôture ouvrante d'un bloc de code : trois accents graves ou plus (un langage peut suivre). */
    private fun clotureOuvrante(debut: String): String? {
        val n = debut.takeWhile { it == '`' }.length
        return if (n >= 3 && '`' !in debut.substring(n)) "`".repeat(n) else null
    }

    /** Lignes réunies par des sauts de ligne, portions recalées. */
    private fun joindre(lignes: List<Lue>): Lue {
        val texte = StringBuilder()
        val portions = mutableListOf<StyleSpan>()
        lignes.forEachIndexed { k, l ->
            if (k > 0) texte.append('\n')
            val decalage = texte.length
            l.portions.forEach { portions += it.copy(start = it.start + decalage, end = it.end + decalage) }
            texte.append(l.texte)
        }
        return Lue(texte.toString(), TextStyles.normalize(portions))
    }

    fun parse(source: String): ParsedNote {
        val lines = source.replace("\r\n", "\n").replace("\r", "\n").split("\n")
        val blocks = mutableListOf<Block>()
        var title: String? = null

        val paragraph = mutableListOf<Lue>()
        val bullets = mutableListOf<Lue>()
        val numbers = mutableListOf<Lue>()
        val tableRows = mutableListOf<List<String>>()
        // Bloc de code ``` ouvert (1.27) : sa clôture et ses lignes, à la lettre.
        var code: Pair<String, MutableList<String>>? = null

        fun flushParagraph() {
            if (paragraph.isNotEmpty()) {
                val lu = joindre(paragraph)
                val texte = lu.texte.trim()
                blocks += Block(type = BlockType.TEXT, text = texte, spans = TextStyles.remap(lu.portions, lu.texte, texte))
                paragraph.clear()
            }
        }

        fun flushBullets() {
            if (bullets.isNotEmpty()) {
                val lu = joindre(bullets)
                blocks += Block(type = BlockType.BULLET, text = lu.texte, spans = lu.portions)
                bullets.clear()
            }
        }

        fun flushNumbers() {
            if (numbers.isNotEmpty()) {
                val lu = joindre(numbers)
                blocks += Block(type = BlockType.NUMBERED, text = lu.texte, spans = lu.portions)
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

        fun lue(texte: String) = codeEnLigne(texte).let { (t, p) -> Lue(t, p) }

        lines.forEachIndexed { index, rawLine ->
            val line = rawLine.trimEnd()
            // Bloc de code (1.27, D-061) : ses lignes à la lettre jusqu'à la clôture.
            val ouvert = code
            if (ouvert != null) {
                val debut = line.trimStart()
                if (debut.startsWith(ouvert.first) && debut.trimStart('`').isBlank()) {
                    blocks += Block(type = BlockType.TEXT, text = ouvert.second.joinToString("\n"), style = Block.STYLE_CODE)
                    code = null
                } else {
                    ouvert.second += rawLine
                }
                return@forEachIndexed
            }
            clotureOuvrante(line.trimStart())?.let { cloture ->
                flushAll()
                code = cloture to mutableListOf()
                return@forEachIndexed
            }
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
                    bullets += lue(bulletRegex.find(line)?.groupValues?.get(2).orEmpty())
                }

                numberedRegex.matches(line) -> {
                    flushParagraph()
                    flushBullets()
                    flushTable()
                    numbers += lue(numberedRegex.find(line)?.groupValues?.get(1).orEmpty())
                }

                else -> {
                    flushBullets()
                    flushNumbers()
                    flushTable()
                    // Sous-titres Markdown et emphase : on garde le texte, sans les marqueurs —
                    // sauf dans le code en ligne, pris à la lettre.
                    val sansTitre = Regex("^#{1,6}\\s+").replace(line.trimStart(), "")
                    val (cleaned, portions) = codeEnLigne(sansTitre) { it.replace("**", "").replace("__", "") }
                    paragraph += Lue(cleaned, portions)
                    if (index == lines.lastIndex) flushParagraph()
                }
            }
        }
        flushAll()
        // Un bloc de code jamais refermé s'arrête à la fin du texte.
        code?.let { (_, lignes) -> blocks += Block(type = BlockType.TEXT, text = lignes.joinToString("\n"), style = Block.STYLE_CODE) }

        return ParsedNote(title = title, blocks = blocks.filter { it.type != BlockType.TEXT || it.text.isNotBlank() })
    }
}
