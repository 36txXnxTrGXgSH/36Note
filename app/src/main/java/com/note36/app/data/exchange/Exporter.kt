package com.note36.app.data.exchange

import android.content.Context
import android.content.Intent
import android.provider.OpenableColumns
import android.util.Log
import android.net.Uri
import android.provider.DocumentsContract
import androidx.core.content.FileProvider
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.Note36Document
import com.note36.app.data.StyleSpan
import com.note36.app.data.lireAvecInconnus
import com.note36.app.util.AppForeground
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FilterOutputStream
import java.io.OutputStream
import java.io.Reader
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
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

    /** Écrit une sauvegarde complète dans [flux], photos comprises. */
    fun ecrireNote36(context: Context, flux: OutputStream, items: List<Item>) =
        Sauvegarde.ecrire(json, flux, items, imagesPour(context, items))

    /** La même, en un texte : pour une petite sauvegarde dont les images sont déjà là. */
    fun toNote36(items: List<Item>, images: Map<String, String> = emptyMap()): String =
        ByteArrayOutputStream()
            .also { flux -> Sauvegarde.ecrire(json, flux, items, images.asSequence().map { it.key to it.value }) }
            .toString("UTF-8")

    /**
     * Les fichiers d'images de ces éléments, un par un, **tels qu'ils sont sur le disque** :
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
    fun imagesPour(context: Context, items: List<Item>): Sequence<Pair<String, String>> =
        items.asSequence().flatMap { it.imageIds }
            .distinct()
            .mapNotNull { id -> ImageStore.lireChiffre(context, id)?.let { id to it } }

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

    /**
     * Les éléments d'un `.36note`, sans ses images. Les identifiants du fichier sont **gardés**
     * (la synchronisation reconnaît ainsi les notes restaurées) ; seul un double, ou un identifiant
     * qui n'en a pas la forme, en reçoit un neuf. C'est la fusion qui évite les collisions.
     */
    fun parseNote36(source: Reader, targetParentId: String?): List<Item> {
        val document = json.lireAvecInconnus(Note36Document.serializer(), Sauvegarde.lire(source))
        val known = HashMap<String, String>()
        val ids = document.items.map { item ->
            val garde = item.id !in known && DocumentMerge.isUuid(item.id)
            (if (garde) item.id else UUID.randomUUID().toString()).also { known.putIfAbsent(item.id, it) }
        }
        return document.items.zip(ids) { item, id ->
            item.copy(
                id = id,
                parentId = item.parentId?.let { known[it] } ?: targetParentId,
                lockOwnerId = item.lockOwnerId?.let { owner -> if (owner == item.id) id else known[owner] ?: id }
                // La date de modification d'origine est conservée : c'est elle qui permet
                // de savoir, à l'import, quelle version d'un même élément est la plus récente.
            )
        }
    }

    fun parseNote36(content: String, targetParentId: String?): List<Item> =
        parseNote36(content.reader(), targetParentId)

    /**
     * Copie un fichier reçu dans le cache, pour le relire autant de fois qu'il faut sans jamais le
     * tenir en mémoire. `null` s'il est vide ou illisible.
     *
     * @throws Sauvegarde.TropGros au-delà de [Sauvegarde.OCTETS_MAX] : mieux vaut refuser
     * franchement qu'importer une sauvegarde tronquée.
     */
    fun copierLeFichierRecu(context: Context, uri: Uri): File? {
        val dossier = File(context.cacheDir, "import").apply { mkdirs() }
        effacerLesAnciens(dossier)
        val copie = File.createTempFile("recu-", ".tmp", dossier)
        var garder = false
        try {
            val flux = context.contentResolver.openInputStream(uri) ?: return null
            var total = 0L
            flux.use { entree ->
                copie.outputStream().use { sortie ->
                    val morceau = ByteArray(64 * 1024)
                    while (true) {
                        val lus = entree.read(morceau)
                        if (lus <= 0) break
                        total += lus
                        if (total > Sauvegarde.OCTETS_MAX) throw Sauvegarde.TropGros()
                        sortie.write(morceau, 0, lus)
                    }
                }
            }
            garder = total > 0
        } catch (e: Sauvegarde.TropGros) {
            throw e
        } catch (e: Exception) {
            Log.e(TAG, "Fichier reçu illisible", e)
        } finally {
            if (!garder) copie.delete()
        }
        return copie.takeIf { garder }
    }

    /** Ce qui traîne d'un partage ou d'un import interrompu. */
    private fun effacerLesAnciens(dossier: File) {
        dossier.listFiles()?.forEach { if (System.currentTimeMillis() - it.lastModified() > 3_600_000) it.delete() }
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

    /** Prépare un fichier à partager. Hors du fil d'affichage dès qu'il peut contenir des photos. */
    fun preparerPartage(context: Context, fileName: String, ecrire: (OutputStream) -> Unit): File {
        val dir = File(context.cacheDir, "shared").apply { mkdirs() }
        effacerLesAnciens(dir)
        return File(dir, fileName).also { fichier -> fichier.outputStream().use(ecrire) }
    }

    /** Ouvre le menu de partage sur un fichier préparé par [preparerPartage]. */
    fun partager(context: Context, fichier: File, mimeType: String) {
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", fichier)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = mimeType
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, fichier.name)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(Intent.createChooser(intent, "Partager avec…"))
        AppForeground.expectExternalActivity()
    }

    /** Partage un contenu texte sous forme de fichier (Markdown, HTML, CSV). */
    fun shareAsFile(context: Context, fileName: String, content: String, mimeType: String) =
        partager(context, preparerPartage(context, fileName) { it.write(content.toByteArray()) }, mimeType)

    /**
     * Prépare une sauvegarde `.36note` hors du fil d'affichage, puis ouvre le menu de partage.
     * Rend ce qu'il faut dire à l'utilisateur, ou `null` si tout va bien.
     */
    suspend fun partagerSauvegarde(context: Context, fileName: String, ecrire: (OutputStream) -> Unit): String? {
        val fichier = withContext(Dispatchers.IO) {
            runCatching { preparerPartage(context, fileName, ecrire) }
                .onFailure { Log.e(TAG, "Sauvegarde impossible à préparer", it) }
                .getOrNull()
        } ?: return "Sauvegarde impossible : la place manque peut-être sur le téléphone."
        partager(context, fichier, "application/json")
        return avisDeTaille(fichier.length())
    }

    /** Ce qu'il faut dire d'une sauvegarde de [octets] : elle doit pouvoir être relue. */
    fun avisDeTaille(octets: Long): String? =
        if (octets <= Sauvegarde.OCTETS_MAX) null
        else "Cette sauvegarde dépasse ${Sauvegarde.OCTETS_MAX / (1024 * 1024)} Mo : 36Note ne saurait pas la relire. " +
            "Faites-en plusieurs, avec « une sélection »."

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
     * Retourne la taille écrite, ou `null` si l'écriture a échoué : un échec doit être dit, pas
     * avalé. Une sauvegarde qu'on croit faite est pire qu'une sauvegarde ratée ; le fichier resté
     * à moitié écrit est donc effacé.
     */
    fun writeToUri(context: Context, uri: Uri, ecrire: (OutputStream) -> Unit): Long? {
        var ouvert = false
        return try {
            val flux = context.contentResolver.openOutputStream(uri, "wt") ?: error("emplacement refusé")
            ouvert = true
            var octets = 0L
            flux.use {
                ecrire(object : FilterOutputStream(it) {
                    override fun write(b: Int) { out.write(b); octets++ }
                    override fun write(b: ByteArray, debut: Int, longueur: Int) { out.write(b, debut, longueur); octets += longueur }
                })
                it.flush()
            }
            octets
        } catch (t: Throwable) {
            Log.e(TAG, "Écriture impossible vers $uri", t)
            // Emplacement refusé avant d'écrire : le fichier choisi est peut-être l'ancienne
            // sauvegarde, intacte. Seul un fichier vide, créé pour rien, s'efface alors.
            if (ouvert || estVide(context, uri)) runCatching { DocumentsContract.deleteDocument(context.contentResolver, uri) }
            null
        }
    }

    private fun estVide(context: Context, uri: Uri): Boolean = runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use {
            it.moveToFirst() && !it.isNull(0) && it.getLong(0) == 0L
        }
    }.getOrNull() == true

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
