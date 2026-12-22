package com.note36.app.data.exchange

import android.content.Context
import android.content.Intent
import android.util.Log
import android.net.Uri
import androidx.core.content.FileProvider
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.Note36Document
import com.note36.app.data.StyleSpan
import com.note36.app.data.lireAvecInconnus
import com.note36.app.util.AppForeground
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlinx.serialization.json.Json

private const val TAG = "36NoteExport"

/**
 * Export / import des notes.
 *
 * Deux formats :
 *  - Markdown (.md) : lisible partout (Android, Windows, macOS, Linux, GitHub, Obsidian…)
 *  - .36note : archive JSON complète (couleurs, tableaux, arborescence, notes protégées)
 *    qui se réimporte à l'identique dans 36Note sur un autre appareil.
 */
object Exporter {

    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true; prettyPrint = true }

    // ---------------------------------------------------------------- Markdown

    /**
     * Le texte d'une cellule suivi d'un [marqueur] par image de la cellule (D-064), séparés par
     * une espace ; sans image, le texte tel quel (les exports d'avant la 1.27 ne changent pas).
     */
    internal fun avecImages(texte: String, nombre: Int, marqueur: String): String =
        if (nombre <= 0) texte else (listOf(texte).filter { it.isNotEmpty() } + List(nombre) { marqueur }).joinToString(" ")

    /** Légende d'une image, ou un mot par défaut : un marqueur vide ne dirait rien au lecteur. */
    private fun legende(bloc: Block): String = bloc.text.trim().ifBlank { "Image" }

    /**
     * Texte d'un bloc ou d'une cellule en Markdown : tel quel, sauf le code en ligne (1.27, D-061)
     * entre accents graves — sans eux, le code se lirait comme du texte. Mêmes règles que le PC
     * (`enrichi::poser` sans emphase) : les marques ne franchissent jamais un saut de ligne et
     * laissent les espaces de bord à l'extérieur ; une suite d'accents graves plus longue que
     * toutes celles du texte, et une espace de chaque côté s'il commence ou finit par l'un d'eux.
     */
    internal fun texteMarkdown(texte: String, portions: List<StyleSpan>): String {
        val utiles = portions.map { (it.start.coerceIn(0, texte.length)) to it.end.coerceIn(0, texte.length) }
            .zip(portions)
            .filter { (bornes, p) -> bornes.first < bornes.second && p.code }
            .map { it.first }
        if (utiles.isEmpty()) return texte
        val bornes = sortedSetOf(0, texte.length)
        utiles.forEach { (debut, fin) -> bornes += debut; bornes += fin }
        texte.forEachIndexed { i, c -> if (c == '\n') { bornes += i; bornes += i + 1 } }
        // Morceaux en code ou non, réunis quand ils se suivent.
        val morceaux = mutableListOf<Triple<Int, Int, Boolean>>()
        bornes.toList().zipWithNext().forEach { (debut, fin) ->
            val code = texte.substring(debut, fin) != "\n" && utiles.any { (d, f) -> d <= debut && fin <= f }
            val dernier = morceaux.lastOrNull()
            if (dernier != null && dernier.third == code) morceaux[morceaux.lastIndex] = Triple(dernier.first, fin, code)
            else morceaux += Triple(debut, fin, code)
        }
        val sortie = StringBuilder(texte.length + 16)
        morceaux.forEach { (debut, fin, code) ->
            val morceau = texte.substring(debut, fin)
            val coeur = morceau.trim()
            if (!code || coeur.isEmpty()) {
                sortie.append(morceau)
                return@forEach
            }
            sortie.append(morceau, 0, morceau.length - morceau.trimStart().length)
            sortie.append(enCode(coeur))
            sortie.append(morceau, morceau.trimEnd().length, morceau.length)
        }
        return sortie.toString()
    }

    /** [coeur] en code en ligne Markdown (`en_code` du PC). */
    private fun enCode(coeur: String): String {
        var plusLongue = 0
        var suite = 0
        coeur.forEach { c ->
            suite = if (c == '`') suite + 1 else 0
            plusLongue = maxOf(plusLongue, suite)
        }
        val marque = "`".repeat(plusLongue + 1)
        val espace = if (coeur.startsWith('`') || coeur.endsWith('`')) " " else ""
        return marque + espace + coeur + espace + marque
    }

    /**
     * Clôture d'un bloc de code : trois accents graves, ou plus si le texte en contient déjà une
     * suite de trois en début de ligne (elle fermerait le bloc trop tôt).
     */
    internal fun clotureDeCode(texte: String): String {
        val plusLongue = texte.split('\n').maxOfOrNull { l -> l.trimStart().takeWhile { it == '`' }.length } ?: 0
        return "`".repeat(maxOf(plusLongue, 2) + 1)
    }

    fun blocksToMarkdown(blocks: List<Block>): String {
        val sb = StringBuilder()
        blocks.forEach { block ->
            when (block.type) {
                // Bloc de code (1.27) : préformaté, à la lettre, entre deux clôtures. Un chapeau
                // est un paragraphe.
                BlockType.TEXT -> if (block.estCode) {
                    val cloture = clotureDeCode(block.text)
                    sb.append(cloture).append('\n').append(block.text).append('\n').append(cloture).append("\n\n")
                } else {
                    sb.append(texteMarkdown(block.text, block.spans)).append("\n\n")
                }

                /*
                 * Markdown ne transporte pas les octets d'une image, et un lien vers un fichier
                 * qui n'accompagne pas le document donnerait une image cassée chez le lecteur.
                 * On écrit donc un marqueur lisible plutôt qu'un lien mort. Seul l'export
                 * `.36note` emporte réellement les images.
                 */
                BlockType.IMAGE -> sb.append("*(image : ").append(legende(block)).append(")*\n\n")

                BlockType.BULLET -> {
                    texteMarkdown(block.text, block.spans).split("\n").forEach { line ->
                        sb.append("- ").append(line).append("\n")
                    }
                    sb.append("\n")
                }

                // La numérotation repart à 1 à chaque bloc : un bloc = une liste.
                BlockType.NUMBERED -> {
                    texteMarkdown(block.text, block.spans).split("\n").forEachIndexed { index, line ->
                        sb.append(index + 1).append(". ").append(line).append("\n")
                    }
                    sb.append("\n")
                }

                BlockType.TABLE -> {
                    val table = block.table ?: return@forEach
                    if (table.rows.isEmpty()) return@forEach
                    val cols = table.colCount
                    table.rows.forEachIndexed { index, row ->
                        sb.append("| ")
                            .append(
                                row.withIndex().joinToString(" | ") { (col, cellule) ->
                                    // Images de la cellule (D-064) : le même marqueur que celui d'un bloc image.
                                    avecImages(
                                        texteMarkdown(cellule, table.spansAt(index, col)).replace("|", "\\|"),
                                        table.imagesAt(index, col).size, "*(image : Image)*"
                                    ).ifBlank { " " }
                                }
                            )
                            .append(" |\n")
                        if (index == 0) {
                            sb.append("|").append(" --- |".repeat(cols)).append("\n")
                        }
                    }
                    sb.append("\n")
                }
            }
        }
        return sb.toString().trimEnd() + "\n"
    }

    fun noteToMarkdown(item: Item, blocks: List<Block>): String {
        val header = StringBuilder()
        header.append("# ").append(item.title.ifBlank { "Note sans titre" }).append("\n\n")
        val date = SimpleDateFormat("dd/MM/yyyy HH:mm", Locale.FRANCE)
            .format(Date(if (item.updatedAt > 0) item.updatedAt else System.currentTimeMillis()))
        header.append("_36Note — ").append(date).append("_\n\n")
        return header.toString() + blocksToMarkdown(blocks)
    }

    /** Export Markdown d'un dossier entier (notes concaténées). */
    fun folderToMarkdown(
        folder: Item,
        all: List<Item>,
        blocksOf: (Item) -> List<Block>?
    ): String {
        val sb = StringBuilder()
        sb.append("# ").append(folder.title.ifBlank { "Dossier" }).append("\n\n")

        fun walk(parentId: String, depth: Int) {
            all.filter { it.parentId == parentId }
                .sortedWith(compareBy({ !it.isFolder }, { it.title.lowercase() }))
                .forEach { child ->
                    val level = "#".repeat((depth + 2).coerceAtMost(6))
                    sb.append(level).append(" ")
                        .append(if (child.isFolder) "📁 " else "")
                        .append(child.title.ifBlank { "Sans titre" })
                        .append("\n\n")
                    if (child.isFolder) {
                        walk(child.id, depth + 1)
                    } else {
                        val blocks = blocksOf(child)
                        if (blocks == null) sb.append("_Note protégée (non exportée)_\n\n")
                        else sb.append(blocksToMarkdown(blocks)).append("\n")
                    }
                }
        }
        walk(folder.id, 0)
        return sb.toString().trimEnd() + "\n"
    }

    // ---------------------------------------------------------------- Google Keep / texte enrichi

    /**
     * Texte destiné à Google Keep (et à toute application acceptant du texte simple) :
     * puces « • », numérotation, et tableaux alignés en colonnes pour rester lisibles.
     */
    fun blocksToKeepText(blocks: List<Block>): String {
        val sb = StringBuilder()
        blocks.forEach { block ->
            when (block.type) {
                BlockType.TEXT -> if (block.text.isNotBlank()) sb.append(block.text.trim()).append("\n\n")

                BlockType.IMAGE -> sb.append("🖼 ").append(legende(block)).append("\n\n")

                BlockType.BULLET -> {
                    block.text.split("\n").filter { it.isNotBlank() }.forEach { line ->
                        sb.append("• ").append(line.trim()).append("\n")
                    }
                    sb.append("\n")
                }

                BlockType.NUMBERED -> {
                    block.text.split("\n").filter { it.isNotBlank() }.forEachIndexed { index, line ->
                        sb.append(index + 1).append(". ").append(line.trim()).append("\n")
                    }
                    sb.append("\n")
                }

                BlockType.TABLE -> {
                    val table = block.table ?: return@forEach
                    if (table.rows.isEmpty()) return@forEach
                    // Une image de cellule (D-064) se signale comme une image de la note : « 🖼 ».
                    val textes = table.rows.mapIndexed { l, row ->
                        row.mapIndexed { c, cell -> avecImages(cell, table.imagesAt(l, c).size, "🖼") }
                    }
                    val widths = IntArray(table.colCount) { column ->
                        textes.maxOf { row -> row.getOrElse(column) { "" }.length }
                    }
                    textes.forEachIndexed { rowIndex, row ->
                        val line = row.mapIndexed { column, cell ->
                            cell.padEnd(widths.getOrElse(column) { cell.length })
                        }.joinToString("  |  ").trimEnd()
                        sb.append(line).append("\n")
                        if (rowIndex == 0 && table.headerRow) {
                            sb.append(widths.joinToString("--+--") { "-".repeat(it) }).append("\n")
                        }
                    }
                    sb.append("\n")
                }
            }
        }
        return sb.toString().trimEnd() + "\n"
    }

    fun noteToKeepText(item: Item, blocks: List<Block>): String {
        val body = blocksToKeepText(blocks)
        val title = item.title.ifBlank { "Note" }
        return "$title\n\n$body"
    }

    /** Version texte enrichi d'un dossier complet (notes concaténées). */
    fun folderToKeepText(folder: Item, all: List<Item>, blocksOf: (Item) -> List<Block>?): String {
        val sb = StringBuilder()
        sb.append(folder.title.ifBlank { "Dossier" }).append("\n\n")

        fun walk(parentId: String, depth: Int) {
            all.filter { it.parentId == parentId }
                .sortedWith(compareBy({ !it.isFolder }, { it.title.lowercase() }))
                .forEach { child ->
                    val indent = "    ".repeat(depth)
                    sb.append(indent)
                        .append(if (child.isFolder) "▸ " else "— ")
                        .append(child.title.ifBlank { "Sans titre" })
                        .append("\n")
                    if (child.isFolder) {
                        walk(child.id, depth + 1)
                    } else {
                        val blocks = blocksOf(child)
                        if (blocks == null) sb.append(indent).append("(note protégée)\n\n")
                        else sb.append(blocksToKeepText(blocks)).append("\n")
                    }
                }
        }
        walk(folder.id, 0)
        return sb.toString().trimEnd() + "\n"
    }

    /** Ouvre le sélecteur de partage en texte simple (Google Keep, messageries, e-mail…). */
    fun shareToKeep(context: Context, title: String, body: String) {
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_SUBJECT, title)
            putExtra(Intent.EXTRA_TITLE, title)
            putExtra(Intent.EXTRA_TEXT, body)
        }
        context.startActivity(Intent.createChooser(intent, "Envoyer vers Google Keep ou une autre app"))
        AppForeground.expectExternalActivity()
    }

    // ---------------------------------------------------------------- .36note

    fun toNote36(items: List<Item>, images: Map<String, String> = emptyMap()): String =
        json.encodeToString(
            Note36Document.serializer(),
            Note36Document(
                exportedAt = System.currentTimeMillis(),
                items = items,
                images = images
            )
        )

    /**
     * Rassemble les fichiers d'images de ces éléments, **tels qu'ils sont sur le disque** :
     * chiffrés.
     *
     * On ne les déchiffre pas, et c'est le point important : la clé de chaque image vit dans son
     * bloc, lui-même chiffré quand la note est protégée. Une sauvegarde d'un coffre reste donc
     * illisible sans le mot de passe, images comprises — alors qu'un export qui les aurait
     * « aplaties » aurait livré les photos en clair à côté d'un texte chiffré.
     *
     * Une image dont le fichier a disparu est simplement absente de la carte : mieux vaut une
     * sauvegarde à laquelle il manque une image qu'un export qui échoue en entier.
     */
    fun imagesPour(context: Context, items: List<Item>): Map<String, String> =
        items.flatMap { it.imageIds }
            .distinct()
            .mapNotNull { id -> ImageStore.lireChiffre(context, id)?.let { id to it } }
            .toMap()

    /**
     * Réinstalle les images d'une sauvegarde. Retourne le nombre de fichiers posés.
     *
     * Les identifiants d'images ne sont **pas** renumérotés à l'import, contrairement à ceux des
     * éléments : ce sont des UUID tirés au hasard, la collision est hors de portée, et les
     * renuméroter obligerait à réécrire des blocs que l'on n'a pas le droit de lire quand la
     * note est protégée.
     */
    fun installerImages(context: Context, content: String): Int = try {
        val document = json.lireAvecInconnus(Note36Document.serializer(), content)
        document.images.count { (id, contenu) -> ImageStore.reposerChiffre(context, id, contenu) }
    } catch (t: Throwable) {
        Log.e(TAG, "Images de la sauvegarde illisibles", t)
        0
    }

    /**
     * Prépare la liste d'éléments à exporter : l'élément et, si c'est un dossier, ses descendants.
     * Si l'élément tire sa protection d'un dossier parent, ce dossier est inclus : sans lui,
     * le destinataire ne pourrait jamais déchiffrer le contenu.
     */
    fun subtree(item: Item, all: List<Item>): List<Item> {
        val owner = item.lockOwnerId
            ?.takeIf { it != item.id }
            ?.let { ownerId -> all.firstOrNull { it.id == ownerId } }

        val result = mutableListOf<Item>()
        if (owner != null) {
            result += owner.copy(parentId = null)
            result += item.copy(parentId = owner.id)
        } else {
            result += item.copy(parentId = null)
        }

        if (item.isFolder) {
            val queue = ArrayDeque<String>()
            queue.add(item.id)
            while (queue.isNotEmpty()) {
                val current = queue.removeFirst()
                all.filter { it.parentId == current }.forEach {
                    result += it
                    if (it.isFolder) queue.add(it.id)
                }
            }
        }
        return result
    }

    /** Analyse un fichier .36note et renumérote les identifiants pour éviter les collisions. */
    fun parseNote36(content: String, targetParentId: String?): List<Item> {
        val document = json.lireAvecInconnus(Note36Document.serializer(), content)
        val mapping = document.items.associate { it.id to UUID.randomUUID().toString() }
        val known = document.items.map { it.id }.toSet()
        return document.items.map { item ->
            item.copy(
                id = mapping.getValue(item.id),
                parentId = item.parentId?.let { mapping[it] } ?: targetParentId,
                lockOwnerId = item.lockOwnerId?.let { owner ->
                    if (owner in known) mapping[owner] else mapping[item.id]
                }
                // La date de modification d'origine est conservée : c'est elle qui permet
                // de savoir, à l'import, quelle version d'un même élément est la plus récente.
            )
        }
    }

    /** Plafond absolu de lecture, quel que soit le plafond demandé par l'appelant. */
    private const val HARD_LIMIT_BYTES = 16L * 1024 * 1024

    const val DEFAULT_MAX_IMPORT_BYTES = 8L * 1024 * 1024

    /**
     * Lit un fichier reçu. Retourne null si le fichier est vide ou dépasse [maxBytes] :
     * mieux vaut refuser franchement qu'importer une note tronquée.
     *
     * La mémoire n'est réservée qu'au fur et à mesure : un plafond de 8 Mo ne doit pas
     * coûter 8 Mo pour lire une note de trois lignes.
     */
    fun readBytes(
        context: Context,
        uri: Uri,
        maxBytes: Long = DEFAULT_MAX_IMPORT_BYTES
    ): ByteArray? = runCatching {
        val limit = maxBytes.coerceIn(0L, HARD_LIMIT_BYTES)
        context.contentResolver.openInputStream(uri)?.use { stream ->
            val output = java.io.ByteArrayOutputStream(DEFAULT_BUFFER_SIZE)
            val chunk = ByteArray(64 * 1024)
            while (true) {
                val read = stream.read(chunk)
                if (read <= 0) break
                output.write(chunk, 0, read)
                if (output.size() > limit) return@use null
            }
            if (output.size() == 0) null else output.toByteArray()
        }
    }.getOrNull()

    /**
     * Lit un fichier reçu, en refusant ce qui n'est manifestement pas une note
     * (fichier trop volumineux ou contenu binaire).
     */
    fun readText(
        context: Context,
        uri: Uri,
        maxBytes: Long = DEFAULT_MAX_IMPORT_BYTES
    ): String? {
        val bytes = readBytes(context, uri, maxBytes) ?: return null
        // Contenu binaire : présence d'octets nuls dans les premiers kilo-octets
        val probe = minOf(bytes.size, 4096)
        if ((0 until probe).any { bytes[it] == 0.toByte() }) return null
        return String(bytes, Charsets.UTF_8)
    }

    // ---------------------------------------------------------------- partage

    fun safeFileName(title: String, extension: String): String {
        val base = title.ifBlank { "note" }
            .replace(Regex("[^\\p{L}\\p{N} _-]"), "")
            .trim()
            .replace(' ', '_')
            .take(60)
            .ifBlank { "note" }
        return "$base.$extension"
    }

    private fun writeShareFile(context: Context, fileName: String, content: String): Uri {
        val dir = File(context.cacheDir, "shared").apply { mkdirs() }
        dir.listFiles()?.forEach { if (System.currentTimeMillis() - it.lastModified() > 3_600_000) it.delete() }
        val file = File(dir, fileName)
        file.writeText(content)
        return FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
    }

    /** Partage un contenu texte sous forme de fichier (Markdown ou .36note). */
    fun shareAsFile(context: Context, fileName: String, content: String, mimeType: String) {
        val uri = writeShareFile(context, fileName, content)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = mimeType
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, fileName)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(Intent.createChooser(intent, "Partager avec…"))
        AppForeground.expectExternalActivity()
    }

    /**
     * Écrit un contenu dans un fichier choisi par l'utilisateur (Documents, Téléchargements,
     * une carte SD, un dossier synchronisé…).
     *
     * ## Pourquoi ce n'est pas un chemin de dossier
     * Depuis Android 10, une application n'écrit plus où elle veut dans le stockage partagé. Le
     * système ouvre un sélecteur, l'utilisateur désigne l'emplacement **et** le nom, et nous
     * recevons une URI valable pour cette écriture-là. C'est plus sûr — 36Note n'obtient aucun
     * droit permanent sur le stockage — et cela évite de demander une permission de fichiers
     * que l'application n'a jamais eue.
     *
     * Retourne `false` si l'écriture a échoué : appelé depuis l'interface, un échec doit être
     * dit, pas avalé. Une sauvegarde qu'on croit faite est pire qu'une sauvegarde ratée.
     */
    fun writeToUri(context: Context, uri: Uri, content: String): Boolean = try {
        context.contentResolver.openOutputStream(uri, "wt")?.use { flux ->
            flux.write(content.toByteArray(Charsets.UTF_8))
            flux.flush()
        } != null
    } catch (t: Throwable) {
        Log.e(TAG, "Écriture impossible vers $uri", t)
        false
    }

    /** Partage le texte brut (utile pour coller dans une messagerie). */
    fun shareAsText(context: Context, title: String, content: String) {
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_SUBJECT, title)
            putExtra(Intent.EXTRA_TEXT, content)
        }
        context.startActivity(Intent.createChooser(intent, "Partager avec…"))
        AppForeground.expectExternalActivity()
    }
}
