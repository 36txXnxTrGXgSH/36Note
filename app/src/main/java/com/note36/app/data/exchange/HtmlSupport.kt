package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Item
import com.note36.app.data.PageWord
import com.note36.app.data.StyleSpan

/**
 * Passerelle HTML — le format d'échange le plus fidèle avec Microsoft OneNote.
 *
 * Export : un document HTML propre (titres, listes, tableaux) que OneNote conserve tel quel
 * quand on l'ouvre ou qu'on le colle dans une page.
 * Import : lecture d'un fichier `.html`, `.htm` ou `.mht` / `.mhtml`
 * (« Page Web à fichier unique », l'export standard de OneNote pour Windows).
 */
object HtmlSupport {

    // ------------------------------------------------------------------ export

    fun escape(text: String): String = text
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")

    private fun paragraphHtml(text: String, spans: List<StyleSpan> = emptyList()): String =
        enLigneHtml(text, spans).replace("\n", "<br>")

    /** Chapeau (1.27, D-061) : la classe `lead` et son rendu en style (14 pt, couleur secondaire). */
    private const val OUVRE_CHAPEAU = "<p class=\"lead\" style=\"font-size:14pt;color:#5b5d72\">"

    /**
     * Texte échappé, avec le menu « Styles » (1.27, D-061, comme le PC) : `<code>` pour le code en
     * ligne, `<tt>` pour la machine à écrire, `text-transform:uppercase` pour les majuscules — le
     * texte reste celui d'origine. Les autres mises en forme ne sont pas exportées ici.
     */
    internal fun enLigneHtml(texte: String, spans: List<StyleSpan>): String {
        val utiles = spans.filter { (it.code || it.mono || it.majuscules) && it.end > it.start }
        if (utiles.isEmpty()) return escape(texte)
        val bornes = sortedSetOf(0, texte.length)
        utiles.forEach { bornes += it.start.coerceIn(0, texte.length); bornes += it.end.coerceIn(0, texte.length) }
        val sortie = StringBuilder()
        bornes.toList().zipWithNext().forEach { (debut, fin) ->
            if (fin <= debut) return@forEach
            val dessus = utiles.filter { it.start <= debut && fin <= it.end }
            val code = dessus.any { it.code }
            val mono = !code && dessus.any { it.mono }
            val majuscules = dessus.any { it.majuscules }
            if (majuscules) sortie.append("<span style=\"text-transform:uppercase\">")
            if (code) sortie.append("<code>")
            if (mono) sortie.append("<tt>")
            sortie.append(escape(texte.substring(debut, fin)))
            if (mono) sortie.append("</tt>")
            if (code) sortie.append("</code>")
            if (majuscules) sortie.append("</span>")
        }
        return sortie.toString()
    }

    /** Éléments d'une liste : lignes non vides, rognées, avec leurs styles en ligne. */
    private fun elementsHtml(block: Block): List<String> =
        PageWord.lignes(block).filter { it.texte.isNotBlank() }.map { ligne ->
            val gauche = ligne.texte.length - ligne.texte.trimStart().length
            val coeur = ligne.texte.trim()
            enLigneHtml(coeur, PageWord.portionsEntre(ligne.portions, gauche, gauche + coeur.length))
        }

    fun blocksToHtmlBody(blocks: List<Block>): String {
        val sb = StringBuilder()
        blocks.forEach { block ->
            when (block.type) {
                // Bloc de code (1.27) : ses lignes à la lettre.
                BlockType.TEXT -> when {
                    block.text.isBlank() -> Unit
                    block.estCode -> sb.append("<pre><code>").append(escape(block.text)).append("</code></pre>\n")
                    block.estChapeau -> sb.append(OUVRE_CHAPEAU).append(paragraphHtml(block.text, block.spans)).append("</p>\n")
                    else -> sb.append("<p>").append(paragraphHtml(block.text, block.spans)).append("</p>\n")
                }

                /*
                 * Un `<img>` exigerait les octets de l'image, donc un accès au stockage que ce
                 * convertisseur n'a pas — il ne reçoit que des blocs. L'export HTML sert à
                 * coller dans OneNote ; il conserve la légende, et l'image se réinsère à la
                 * main. Le format `.36note` reste le seul à tout transporter.
                 */
                BlockType.IMAGE -> sb.append("<p><em>[image : ")
                    .append(escape(block.text.trim().ifBlank { "sans légende" }))
                    .append("]</em></p>\n")

                BlockType.BULLET, BlockType.NUMBERED -> {
                    val items = elementsHtml(block)
                    if (items.isNotEmpty()) {
                        val balise = if (block.type == BlockType.BULLET) "ul" else "ol"
                        // Liste chapeau : le rendu du chapeau sur la liste entière.
                        sb.append("<").append(balise)
                        if (block.estChapeau) sb.append(" class=\"lead\" style=\"font-size:14pt;color:#5b5d72\"")
                        sb.append(">\n")
                        items.forEach { sb.append("  <li>").append(it).append("</li>\n") }
                        sb.append("</").append(balise).append(">\n")
                    }
                }

                BlockType.TABLE -> {
                    val table = block.table ?: return@forEach
                    if (table.rows.isEmpty()) return@forEach
                    sb.append("<table border=\"1\" cellspacing=\"0\" cellpadding=\"6\">\n")
                    table.rows.forEachIndexed { index, row ->
                        sb.append("  <tr>")
                        val tag = if (index == 0 && table.headerRow) "th" else "td"
                        row.forEachIndexed { col, cell ->
                            sb.append("<").append(tag).append(">")
                                .append(enLigneHtml(cell, table.spansAt(index, col)))
                                // Images de la cellule (D-064) : le même marqueur que celui d'un bloc image.
                                .append("<em>[image]</em>".repeat(table.imagesAt(index, col).size).let { if (it.isEmpty() || cell.isEmpty()) it else " $it" })
                                .append("</").append(tag).append(">")
                        }
                        sb.append("</tr>\n")
                    }
                    sb.append("</table>\n")
                }
            }
        }
        return sb.toString()
    }

    /** Document HTML complet, prêt à être ouvert ou collé dans OneNote. */
    fun noteToHtml(title: String, blocks: List<Block>): String = buildString {
        append("<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n")
        append("<meta charset=\"utf-8\">\n")
        append("<title>").append(escape(title.ifBlank { "Note" })).append("</title>\n")
        append(
            "<style>body{font-family:Calibri,Segoe UI,Arial,sans-serif;font-size:11pt;}" +
                "table{border-collapse:collapse;}th{background:#f0f0f0;text-align:left;}" +
                // Menu « Styles » (1.27) : code en ligne et bloc de code sur un fond gris.
                "code,tt,pre{font-family:Consolas,monospace;}code{background:#eeeef2;border-radius:3px;}" +
                "pre{background:#eeeef2;padding:6px 10px;border-radius:4px;overflow-x:auto;}pre code{background:none;}</style>\n"
        )
        append("</head>\n<body>\n")
        append("<h1>").append(escape(title.ifBlank { "Note" })).append("</h1>\n")
        append(blocksToHtmlBody(blocks))
        append("</body>\n</html>\n")
    }

    /** Document HTML d'un dossier entier : une section de titre par note. */
    fun folderToHtml(
        folder: Item,
        all: List<Item>,
        blocksOf: (Item) -> List<Block>?
    ): String = buildString {
        append("<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n<meta charset=\"utf-8\">\n")
        append("<title>").append(escape(folder.title.ifBlank { "Dossier" })).append("</title>\n")
        append(
            "<style>body{font-family:Calibri,Segoe UI,Arial,sans-serif;font-size:11pt;}" +
                "table{border-collapse:collapse;}th{background:#f0f0f0;text-align:left;}" +
                // Menu « Styles » (1.27) : code en ligne et bloc de code sur un fond gris.
                "code,tt,pre{font-family:Consolas,monospace;}code{background:#eeeef2;border-radius:3px;}" +
                "pre{background:#eeeef2;padding:6px 10px;border-radius:4px;overflow-x:auto;}pre code{background:none;}</style>\n"
        )
        append("</head>\n<body>\n")
        append("<h1>").append(escape(folder.title.ifBlank { "Dossier" })).append("</h1>\n")

        fun walk(parentId: String, depth: Int) {
            all.filter { it.parentId == parentId }
                .sortedWith(compareBy({ !it.isFolder }, { it.title.lowercase() }))
                .forEach { child ->
                    val level = (depth + 2).coerceAtMost(6)
                    append("<h").append(level).append(">")
                        .append(escape(child.title.ifBlank { "Sans titre" }))
                        .append("</h").append(level).append(">\n")
                    if (child.isFolder) {
                        walk(child.id, depth + 1)
                    } else {
                        val blocks = blocksOf(child)
                        if (blocks == null) append("<p><em>Note protégée (non exportée)</em></p>\n")
                        else append(blocksToHtmlBody(blocks))
                    }
                }
        }
        walk(folder.id, 0)
        append("</body>\n</html>\n")
    }

    // ------------------------------------------------------------------ import

    fun looksLikeHtml(text: String): Boolean {
        val head = text.take(2000).lowercase()
        return head.contains("<html") || head.contains("<!doctype html") ||
            head.contains("mime-version:") || head.contains("<body") ||
            (head.contains("<p>") && head.contains("</p>"))
    }

    /** Extrait la partie HTML d'un fichier .mht (MIME HTML) et la décode si nécessaire. */
    fun extractFromMht(source: String): String {
        val normalized = source.replace("\r\n", "\n")
        val lower = normalized.lowercase()
        val htmlPartIndex = lower.indexOf("content-type: text/html")
        if (htmlPartIndex < 0) return source

        val headerEnd = normalized.indexOf("\n\n", htmlPartIndex)
        if (headerEnd < 0) return source

        // Les en-têtes de la partie peuvent précéder la ligne Content-Type
        // (Word et OneNote écrivent souvent Content-Transfer-Encoding avant) :
        // on repart donc du début de la partie MIME.
        val partStart = normalized.lastIndexOf("\n--", htmlPartIndex).coerceAtLeast(0)
        val headers = normalized.substring(partStart, headerEnd).lowercase()

        var body = normalized.substring(headerEnd).trimStart('\n')

        // Fin de la partie : la frontière réelle déclarée dans l'en-tête multipart
        val boundary = Regex("boundary=\"?([^\";\\n]+)\"?").find(normalized)?.groupValues?.get(1)?.trim()
        if (!boundary.isNullOrEmpty()) {
            val end = body.indexOf("\n--$boundary")
            if (end >= 0) body = body.substring(0, end)
        }

        val charset = Regex("charset=\"?([\\w-]+)\"?").find(headers)?.groupValues?.get(1)
        return when {
            headers.contains("quoted-printable") -> decodeQuotedPrintable(body, charset)
            headers.contains("base64") -> runCatching {
                // Le décodeur « MIME » ignore les retours à la ligne et les caractères
                // étrangers à l'alphabet, exactement ce qu'exige une partie de fichier .mht.
                String(java.util.Base64.getMimeDecoder().decode(body), charsetOrUtf8(charset))
            }.getOrDefault(body)

            else -> body
        }
    }

    private fun charsetOrUtf8(name: String?): java.nio.charset.Charset =
        runCatching { java.nio.charset.Charset.forName(name) }.getOrDefault(Charsets.UTF_8)

    fun decodeQuotedPrintable(source: String, charsetName: String? = null): String {
        val bytes = java.io.ByteArrayOutputStream()
        var index = 0
        val text = source.replace("\r\n", "\n")
        while (index < text.length) {
            val char = text[index]
            when {
                char == '=' && index + 1 < text.length && text[index + 1] == '\n' -> index += 2
                char == '=' && index + 2 < text.length -> {
                    val hex = text.substring(index + 1, index + 3)
                    val value = hex.toIntOrNull(16)
                    if (value != null) {
                        bytes.write(value)
                        index += 3
                    } else {
                        bytes.write(char.code)
                        index++
                    }
                }

                else -> {
                    bytes.write(char.toString().toByteArray(Charsets.UTF_8))
                    index++
                }
            }
        }
        return String(bytes.toByteArray(), charsetOrUtf8(charsetName))
    }

    private val entities = mapOf(
        "nbsp" to " ", "amp" to "&", "lt" to "<", "gt" to ">", "quot" to "\"",
        "apos" to "'", "eacute" to "é", "egrave" to "è", "agrave" to "à", "ccedil" to "ç",
        "ugrave" to "ù", "ocirc" to "ô", "icirc" to "î", "acirc" to "â", "ecirc" to "ê",
        "euro" to "€", "hellip" to "…", "rsquo" to "'", "lsquo" to "'",
        "ldquo" to "“", "rdquo" to "”", "ndash" to "–", "mdash" to "—", "bull" to "•"
    )

    /** Au-delà d'Unicode, ce n'est pas un caractère : l'écriture d'origine reste telle quelle. */
    private fun caractere(code: Int?): String? =
        code?.takeIf(Character::isValidCodePoint)?.let { String(Character.toChars(it)) }

    fun decodeEntities(text: String): String =
        Regex("&(#x?[0-9a-fA-F]+|[a-zA-Z]+);").replace(text) { match ->
            val body = match.groupValues[1]
            when {
                body.startsWith("#x", ignoreCase = true) ->
                    caractere(body.drop(2).toIntOrNull(16)) ?: match.value

                body.startsWith("#") ->
                    caractere(body.drop(1).toIntOrNull()) ?: match.value

                else -> entities[body.lowercase()] ?: match.value
            }
        }
}
