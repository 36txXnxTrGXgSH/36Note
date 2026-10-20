package com.note36.app.data.exchange

import com.note36.app.data.Item
import com.note36.app.data.ParsedNote

/**
 * Choisit le bon lecteur selon le contenu reçu :
 * `.36note`, Word (`.docx`, export OneNote), HTML / MHT (page web OneNote), Markdown ou texte brut.
 */
object ImportRouter {

    sealed interface Outcome {
        /** Archive 36Note complète : arborescence prête à être ajoutée. */
        data class Document(val items: List<Item>) : Outcome

        /** Contenu converti en une note unique. */
        data class Note(val parsed: ParsedNote) : Outcome

        /** Rien d'exploitable. */
        data object Empty : Outcome
    }

    /** [fileName] est le nom d'origine, extension comprise : elle sert à reconnaître le format. */
    fun route(bytes: ByteArray, fileName: String? = null, targetParentId: String? = null): Outcome {
        if (bytes.isEmpty()) return Outcome.Empty

        if (DocxImporter.isDocx(bytes)) {
            val parsed = DocxImporter.parse(bytes, fallbackTitle = titleFrom(fileName))
            return if (parsed == null || parsed.blocks.isEmpty()) Outcome.Empty else Outcome.Note(parsed)
        }

        // Contenu binaire non reconnu : on refuse plutôt que de créer une note illisible
        val probe = minOf(bytes.size, 4096)
        if ((0 until probe).any { bytes[it] == 0.toByte() }) return Outcome.Empty

        return routeText(String(bytes, Charsets.UTF_8), fileName, targetParentId)
    }

    fun routeText(
        text: String,
        fileName: String? = null,
        targetParentId: String? = null
    ): Outcome {
        // Le marqueur d'ordre des octets (BOM) n'est pas un espace : sans ce retrait,
        // une archive .36note serait prise pour du texte.
        val trimmed = text.removePrefix("﻿").trim()
        if (trimmed.isEmpty()) return Outcome.Empty

        if (trimmed.startsWith("{")) {
            val items = runCatching { Exporter.parseNote36(trimmed, targetParentId) }.getOrNull()
            if (!items.isNullOrEmpty()) return Outcome.Document(items)
        }

        val parsed = when {
            HtmlSupport.looksLikeHtml(trimmed) -> HtmlImporter.parse(trimmed)
            CsvSupport.looksLikeCsv(trimmed, fileName) ->
                CsvSupport.toParsedNote(trimmed, fileName) ?: MarkdownImporter.parse(trimmed)

            else -> MarkdownImporter.parse(trimmed)
        }

        if (parsed.blocks.isEmpty()) return Outcome.Empty
        return Outcome.Note(
            if (parsed.title.isNullOrBlank()) ParsedNote(titleFrom(fileName), parsed.blocks) else parsed
        )
    }

    /** Titre proposé à partir du nom de fichier, sans son extension. */
    private fun titleFrom(fileName: String?): String? =
        fileName?.substringBeforeLast('.')?.takeIf { it.isNotBlank() }
}
