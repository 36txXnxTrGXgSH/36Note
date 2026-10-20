package com.note36.app.data.exchange

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Item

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

    private fun paragraphHtml(text: String): String =
        escape(text).replace("\n", "<br>")

    fun blocksToHtmlBody(blocks: List<Block>): String {
        val sb = StringBuilder()
        blocks.forEach { block ->
            when (block.type) {
                BlockType.TEXT ->
                    if (block.text.isNotBlank()) sb.append("<p>").append(paragraphHtml(block.text)).append("</p>\n")

                /*
                 * Un `<img>` exigerait les octets de l'image, donc un accès au stockage que ce
                 * convertisseur n'a pas — il ne reçoit que des blocs. L'export HTML sert à
                 * coller dans OneNote ; il conserve la légende, et l'image se réinsère à la
                 * main. Le format `.36note` reste le seul à tout transporter.
                 */
                BlockType.IMAGE -> sb.append("<p><em>[image : ")
                    .append(escape(block.text.trim().ifBlank { "sans légende" }))
                    .append("]</em></p>\n")

                BlockType.BULLET -> {
                    val items = block.text.split("\n").filter { it.isNotBlank() }
                    if (items.isNotEmpty()) {
                        sb.append("<ul>\n")
                        items.forEach { sb.append("  <li>").append(escape(it.trim())).append("</li>\n") }
                        sb.append("</ul>\n")
                    }
                }

                BlockType.NUMBERED -> {
                    val items = block.text.split("\n").filter { it.isNotBlank() }
                    if (items.isNotEmpty()) {
                        sb.append("<ol>\n")
                        items.forEach { sb.append("  <li>").append(escape(it.trim())).append("</li>\n") }
                        sb.append("</ol>\n")
                    }
                }

                BlockType.TABLE -> {
                    val table = block.table ?: return@forEach
                    if (table.rows.isEmpty()) return@forEach
                    sb.append("<table border=\"1\" cellspacing=\"0\" cellpadding=\"6\">\n")
                    table.rows.forEachIndexed { index, row ->
                        sb.append("  <tr>")
                        val tag = if (index == 0 && table.headerRow) "th" else "td"
                        row.forEach { cell ->
                            sb.append("<").append(tag).append(">")
                                .append(escape(cell))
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
                "table{border-collapse:collapse;}th{background:#f0f0f0;text-align:left;}</style>\n"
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
                "table{border-collapse:collapse;}th{background:#f0f0f0;text-align:left;}</style>\n"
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

    fun decodeEntities(text: String): String =
        Regex("&(#x?[0-9a-fA-F]+|[a-zA-Z]+);").replace(text) { match ->
            val body = match.groupValues[1]
            when {
                body.startsWith("#x", ignoreCase = true) ->
                    body.drop(2).toIntOrNull(16)?.let { String(Character.toChars(it)) } ?: match.value

                body.startsWith("#") ->
                    body.drop(1).toIntOrNull()?.let { String(Character.toChars(it)) } ?: match.value

                else -> entities[body.lowercase()] ?: match.value
            }
        }
}
