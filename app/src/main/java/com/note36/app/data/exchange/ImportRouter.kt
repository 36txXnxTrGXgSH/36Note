package com.note36.app.data.exchange

import android.content.Context
import android.net.Uri
import com.note36.app.data.Item
import com.note36.app.data.ParsedNote
import java.io.File

/**
 * Choisit le bon lecteur selon le contenu reçu :
 * `.36note`, Word (`.docx`, export OneNote), HTML / MHT (page web OneNote), Markdown ou texte brut.
 */
object ImportRouter {

    sealed interface Outcome {
        /** Archive 36Note complète : arborescence prête à être ajoutée, et ses photos. */
        data class Document(val items: List<Item>, val images: ImagesRecues? = null) : Outcome

        /** Contenu converti en une note unique. */
        data class Note(val parsed: ParsedNote) : Outcome

        /** Rien d'exploitable. */
        data object Empty : Outcome

        /** Trop gros pour être lu en entier : refusé, plutôt que tronqué. */
        data object TropGros : Outcome
    }

    /** Un document (Word, page web…) se lit d'un bloc : borné plus bas qu'une sauvegarde. */
    private const val DOCUMENT_MAX = 8L * 1024 * 1024

    /**
     * Lit et reconnaît le fichier désigné par [uri]. Les photos d'une sauvegarde restent dans le
     * fichier copié jusqu'à la fin de l'import ([Outcome.Document.images]).
     */
    fun routeUri(context: Context, uri: Uri, fileName: String? = null): Outcome {
        var copie: File? = null
        var garder = false
        return try {
            val fichier = Exporter.copierLeFichierRecu(context, uri) ?: return Outcome.Empty
            copie = fichier
            val items = if (commenceParUneAccolade(fichier)) lireSauvegarde(fichier) else null
            when {
                !items.isNullOrEmpty() -> {
                    garder = true
                    Outcome.Document(items, ImagesRecues(oublier = { fichier.delete() }) { fichier.bufferedReader() })
                }
                fichier.length() > DOCUMENT_MAX -> if (items == null) Outcome.TropGros else Outcome.Empty
                else -> route(fichier.readBytes(), fileName)
            }
        } catch (e: Sauvegarde.TropGros) {
            Outcome.TropGros
        } catch (e: OutOfMemoryError) {
            Outcome.TropGros
        } finally {
            if (!garder) copie?.delete()
        }
    }

    private fun commenceParUneAccolade(fichier: File): Boolean = fichier.bufferedReader().use { source ->
        generateSequence { source.read().takeIf { it >= 0 }?.toChar() }
            .firstOrNull { !it.isWhitespace() && it != '\uFEFF' } == '{'
    }

    /** Les éléments, une liste vide si le fichier est une sauvegarde abîmée. */
    private fun lireSauvegarde(fichier: File): List<Item> = try {
        fichier.bufferedReader().use { Exporter.parseNote36(it, null) }
    } catch (e: Sauvegarde.TropGros) {
        throw e
    } catch (e: Exception) {
        emptyList()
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
        val trimmed = text.removePrefix("\uFEFF").trim()
        if (trimmed.isEmpty()) return Outcome.Empty

        if (trimmed.startsWith("{")) {
            val items = runCatching { Exporter.parseNote36(trimmed, targetParentId) }.getOrNull()
            if (!items.isNullOrEmpty()) return Outcome.Document(items, ImagesRecues { trimmed.reader() })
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
