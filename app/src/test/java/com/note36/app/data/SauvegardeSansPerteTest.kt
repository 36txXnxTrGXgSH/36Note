package com.note36.app.data

import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.exchange.DocumentMerge
import com.note36.app.data.exchange.DocxImporter
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.HtmlImporter
import com.note36.app.data.exchange.HtmlSupport
import com.note36.app.data.exchange.MergeStrategy
import com.note36.app.data.exchange.ImportRouter
import com.note36.app.ui.DEJA_A_JOUR
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.PENDING_IMPORT
import com.note36.app.ui.exportedBackup
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.UUID
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Une sauvegarde relue doit rendre **toutes** les notes, sans en écraser une par une autre, ni par
 * une version plus ancienne. Notes inventées.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class SauvegardeSansPerteTest {

    private val fil = StandardTestDispatcher()
    private lateinit var app: Note36App
    private lateinit var viewModel: NotesViewModel

    @Before
    fun setUp() {
        Dispatchers.setMain(fil)
        app = ApplicationProvider.getApplicationContext()
        viewModel = NotesViewModel(app).apply { computeDispatcher = fil }
    }

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun note(
        titre: String, texte: String, creee: Long = 1, modifiee: Long = 1, ouverte: Long = 0,
        id: String = UUID.randomUUID().toString(), dossier: String? = null, expire: Long? = null
    ) = Item(
        id = id, parentId = dossier, type = ItemType.NOTE, title = titre, createdAt = creee, updatedAt = modifiee,
        openedAt = ouverte, expiresAt = expire, blocks = listOf(Block(id = "b", type = BlockType.TEXT, text = texte))
    )

    /** La base après la fusion. */
    private fun fusionner(existantes: List<Item>, importees: List<Item>, choix: MergeStrategy = MergeStrategy.NEWEST): List<Item> {
        val r = DocumentMerge.merge(importees, existantes, strategy = choix)
        return existantes.map { r.replaced[it.id] ?: it } + r.inserted
    }

    private fun textes(items: List<Item>) = items.filter { it.isNote }.map { it.blocks.first().text }.sorted()

    // ------------------------------------------------------------ notes de même titre

    @Test
    fun `deux notes de meme titre reviennent toutes les deux`() {
        val sauvegarde = listOf(note("Nouvelle note", "pain", creee = 1), note("Nouvelle note", "vis", creee = 2))
        for (choix in MergeStrategy.entries) assertEquals(listOf("pain", "vis"), textes(fusionner(emptyList(), sauvegarde, choix)))
    }

    @Test
    fun `reimporter sa propre sauvegarde ne melange pas les notes de meme titre`() {
        val base = listOf(
            note("Courses", "récente", creee = 1, modifiee = 2000),
            note("Courses", "ancienne", creee = 2, modifiee = 1000)
        )
        for (choix in MergeStrategy.entries) assertEquals(listOf("ancienne", "récente"), textes(fusionner(base, base, choix)))
    }

    @Test
    fun `une sauvegarde d'avant les identifiants gardes ne double rien non plus`() {
        val base = listOf(note("Courses", "pain", creee = 1), note("Courses", "vis", creee = 2))
        val renumerotee = base.map { it.copy(id = UUID.randomUUID().toString()) }
        for (choix in MergeStrategy.entries) assertEquals(listOf("pain", "vis"), textes(fusionner(base, renumerotee, choix)))
    }

    @Test
    fun `une note importee ne remplace jamais au hasard une de deux homonymes`() {
        val base = listOf(note("Courses", "pain", creee = 1), note("Courses", "vis", creee = 2))
        val seule = listOf(note("Courses", "clous", creee = 3, modifiee = 9))
        for (choix in MergeStrategy.entries) assertEquals(listOf("clous", "pain", "vis"), textes(fusionner(base, seule, choix)))
    }

    @Test
    fun `renommee depuis la sauvegarde, la note est reconnue et pas doublee`() {
        val avant = note("Courses", "pain", modifiee = 1000)
        val renommee = avant.copy(title = "Liste du samedi", updatedAt = 2000)
        assertEquals(listOf("Liste du samedi"), fusionner(listOf(renommee), listOf(avant)).map { it.title })
    }

    // ------------------------------------------------------------ la plus récente

    @Test
    fun `une ancienne version seulement relue ne remplace pas la correction`() {
        val corrigee = note("Recette", "200 g", modifiee = 11_00)
        val ancienne = corrigee.copy(id = UUID.randomUUID().toString(), updatedAt = 9_00, openedAt = 11_55,
            blocks = listOf(Block(id = "b", type = BlockType.TEXT, text = "2 kg")))
        assertEquals(listOf("200 g"), textes(fusionner(listOf(corrigee), listOf(ancienne))))
    }

    // ------------------------------------------------------------ éléments temporaires

    @Test
    fun `un dossier temporaire dont l'echeance est passee revient pour de bon`() {
        val dossier = Item(type = ItemType.FOLDER, title = "Voyage", expiresAt = 5, createdAt = 1, updatedAt = 1)
        val r = DocumentMerge.merge(listOf(dossier, note("Billets", "quai 4", dossier = dossier.id, expire = 5)), emptyList())
        assertEquals(2, r.inserted.size)
        assertTrue("Supprimé trente secondes après l'import", r.inserted.none { it.expiresAt != null })
    }

    // ------------------------------------------------------------ identifiants

    @Test
    fun `restaurer garde les identifiants, le PC reconnait ses notes`() {
        val dossier = Item(type = ItemType.FOLDER, title = "Maison", createdAt = 1, updatedAt = 1)
        val origine = listOf(dossier, note("Travaux", "plinthes", dossier = dossier.id))
        val lue = Exporter.parseNote36(Exporter.toNote36(origine), null)
        val restauree = DocumentMerge.merge(lue, emptyList()).inserted
        assertEquals(origine.map { it.id }.toSet(), restauree.map { it.id }.toSet())
        assertEquals(dossier.id, restauree.first { it.isNote }.parentId)
    }

    @Test
    fun `un identifiant qui n'en a pas la forme est remplace`() {
        val lue = Exporter.parseNote36(Exporter.toNote36(listOf(note("Essai", "x", id = "../../ailleurs"))), null)
        assertNotNull(UUID.fromString(lue.single().id))
    }

    @Test
    fun `un dossier renomme depuis la sauvegarde ne revient pas en double`() {
        fun dossier(titre: String) = Item(id = "11111111-1111-4111-8111-111111111111", type = ItemType.FOLDER, title = titre, createdAt = 1, updatedAt = 1)
        val dedans = note("Réunion", "lundi", dossier = "11111111-1111-4111-8111-111111111111")
        for (choix in MergeStrategy.entries) {
            val base = fusionner(listOf(dossier("Boulot"), dedans), listOf(dossier("Travail"), dedans), choix)
            assertEquals(listOf("Boulot"), base.filter { it.isFolder }.map { it.title })
            assertEquals(1, base.count { it.isNote })
        }
    }

    @Test
    fun `un dossier protege renomme garde ses notes sans les doubler`() {
        val (verrou, _) = Crypto.createLock("essai")
        val id = "11111111-1111-4111-8111-111111111111"
        fun dossier(titre: String) = Item(id = id, type = ItemType.FOLDER, title = titre, createdAt = 1, updatedAt = 1, lock = verrou, lockOwnerId = id)
        val dedans = note("Banque", "", dossier = id).copy(blocks = emptyList(), encrypted = "chiffre", lockOwnerId = id)
        val base = fusionner(listOf(dossier("Privé"), dedans), listOf(dossier("Coffre"), dedans))
        assertEquals(listOf("Privé", "Banque"), base.map { it.title })
    }

    // ------------------------------------------------------------ images et taille

    @Test
    fun `l'import des Reglages remet aussi les photos`() = runTest(fil) {
        val image = Bitmap.createBitmap(30, 30, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.BLUE) }
        val octets = ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        val photo = ImageStore.enregistrerOctets(app, octets)!!
        val item = note("Album", "").copy(blocks = listOf(Block(type = BlockType.IMAGE, image = photo)), imageIds = listOf(photo.id))
        app.repository.upsert(item)
        val sauvegarde = viewModel.exportedBackup()
        app.repository.delete(item.id)
        ImageStore.effacer(app, listOf(photo.id))

        val lus = viewModel.lireFichier(fichierDe(sauvegarde)) as ImportRouter.Outcome.Document
        assertEquals(1, viewModel.importParsed(lus, lus.items.map { it.id }.toSet()))

        assertNotNull("Photo perdue à la restauration", ImageStore.lire(app, photo))
    }

    @Test
    fun `une sauvegarde de douze megaoctets se relit`() {
        val lourde = Exporter.toNote36(listOf(note("Album", "x")), mapOf("image" to "A".repeat(12 * 1024 * 1024)))
        val lue = ImportRouter.routeUri(app, fichierDe(lourde))
        assertTrue("Enregistrée, mais impossible à relire : $lue", lue is ImportRouter.Outcome.Document)
    }

    @Test
    fun `les photos d'un import annule ne restent pas sur le telephone`() = runTest(fil) {
        val item = note("Album", "").copy(imageIds = listOf("photo-1"))
        app.repository.upsert(item)
        val sauvegarde = Exporter.toNote36(listOf(item.copy(updatedAt = 9)), mapOf("photo-1" to "chiffre", "photo-2" to "chiffre"))

        assertEquals(PENDING_IMPORT, viewModel.importUri(fichierDe(sauvegarde)))
        assertTrue(!ImageStore.existe(app, "photo-1"))
        viewModel.cancelPendingImport()

        assertTrue(!ImageStore.existe(app, "photo-1"))
        assertTrue("Fichier reçu oublié dans le cache", File(app.cacheDir, "import").listFiles().orEmpty().isEmpty())
    }

    @Test
    fun `seules les photos des notes importees sont installees`() = runTest(fil) {
        val item = note("Album", "").copy(imageIds = listOf("photo-1"))
        val sauvegarde = Exporter.toNote36(listOf(item), mapOf("photo-1" to "chiffre", "photo-2" to "chiffre"))
        assertEquals(1, viewModel.importUri(fichierDe(sauvegarde)))
        assertTrue(ImageStore.existe(app, "photo-1"))
        assertTrue("Photo que rien ne cite", !ImageStore.existe(app, "photo-2"))
        assertTrue(File(app.cacheDir, "import").listFiles().orEmpty().isEmpty())
    }

    @Test
    fun `reimporter la meme sauvegarde remet les photos qui manquent`() = runTest(fil) {
        val item = note("Album", "").copy(imageIds = listOf("photo-1"))
        app.repository.upsert(item)
        val sauvegarde = Exporter.toNote36(listOf(item), mapOf("photo-1" to "chiffre"))

        viewModel.importUri(fichierDe(sauvegarde))
        viewModel.confirmPendingImport(MergeStrategy.NEWEST)
        testScheduler.advanceUntilIdle()

        assertTrue("« Déjà à jour », photo toujours introuvable", ImageStore.existe(app, "photo-1"))
    }

    @Test
    fun `une photo qui ne s'ecrit pas est annoncee`() = runTest(fil) {
        File(app.filesDir, "images").apply { deleteRecursively() }.writeText("la place est prise")
        val item = note("Album", "").copy(imageIds = listOf("photo-1"))
        assertEquals(1, viewModel.importUri(fichierDe(Exporter.toNote36(listOf(item), mapOf("photo-1" to "chiffre")))))
        assertTrue("Succès annoncé sans la photo", viewModel.importMessage.orEmpty().contains("photos"))
    }

    @Test
    fun `une sauvegarde que l'emplacement refuse n'efface pas l'ancienne`() {
        org.robolectric.Robolectric.buildContentProvider(EmplacementFerme::class.java).create("essai.ferme")
        val ancienne = Uri.parse("content://essai.ferme/document/ancienne")
        assertEquals(null, Exporter.writeToUri(app, ancienne) { it.write(1) })
        assertTrue("L'ancienne sauvegarde, intacte, a été effacée", EmplacementFerme.effaces.isEmpty())
    }

    @Test
    fun `une image recue ne s'ecrit pas ailleurs que chez les images`() {
        assertTrue(!ImageStore.reposerChiffre(app, "../evadee", "contenu"))
        assertTrue(!File(app.filesDir, "evadee.img").exists())
    }

    @Test
    fun `une sauvegarde sans rien de neuf le dit, au lieu de parler d'un fichier illisible`() = runTest(fil) {
        val dossier = Item(type = ItemType.FOLDER, title = "Maison", createdAt = 1, updatedAt = 1)
        app.repository.upsert(dossier)
        assertEquals(DEJA_A_JOUR, viewModel.importUri(fichierDe(Exporter.toNote36(listOf(dossier)))))
    }

    @Test
    fun `la sauvegarde se lit quel que soit l'ordre de ses champs`() {
        val note = note("Titre \"entre guillemets\"", "\"images\": {}, une accolade } et un \\ à la fin \\")
        val propre = Exporter.toNote36(listOf(note), mapOf("a" to "un", "b" to "deux"))
        val melangee = "\uFEFF {\"images\":{\"a\":\"u\\u006e\",\"c\":[1,{\"x\":\"}\"}]},\"futur\":[{}],\"items\":" +
            propre.substringAfter("\"items\":").substringBeforeLast("\"images\"").trim().trimEnd(',') + "}"
        for (texte in listOf(propre, melangee)) {
            val images = mutableMapOf<String, String>()
            com.note36.app.data.exchange.Sauvegarde.lire(texte.reader(), { it == "a" }) { id, contenu -> images[id] = contenu }
            assertEquals(mapOf("a" to "un"), images)
            assertEquals(listOf(note.blocks.first().text), textes(Exporter.parseNote36(texte, null)))
        }
        for (coupee in listOf(propre.dropLast(1), propre.take(40), "{", "", "{\"items\":[]")) {
            assertTrue(coupee, runCatching { Exporter.parseNote36(coupee, null) }.isFailure)
        }
    }

    private fun fichierDe(contenu: String): Uri =
        Uri.fromFile(File(app.filesDir, "recue.36note").apply { writeText(contenu) })

    // ------------------------------------------------------------ documents venus d'ailleurs

    @Test
    fun `une entite hors Unicode ne fait pas tomber l'import`() {
        assertEquals("a&#x110000;b", HtmlSupport.decodeEntities("a&#x110000;b"))
        assertEquals("a&#9999999;b", HtmlSupport.decodeEntities("a&#9999999;b"))
        assertEquals("aéb", HtmlSupport.decodeEntities("a&#233;b"))
    }

    @Test
    fun `le texte autour d'un tableau dans un tableau est garde`() {
        val html = "<table><tr><td>Avant<table><tr><td>Dedans</td></tr></table>Après</td></tr></table>"
        val tout = HtmlImporter.parse(html).blocks.joinToString("|") { b -> b.text + b.table?.rows?.flatten().orEmpty().joinToString("|") }
        for (mot in listOf("Avant", "Dedans", "Après")) assertTrue("« $mot » perdu : $tout", mot in tout)
    }

    @Test
    fun `deux paragraphes d'une cellule Word restent separes`() {
        val xml = """<w:document xmlns:w="x"><w:body><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Lundi</w:t></w:r></w:p>""" +
            """<w:p><w:r><w:t>Mardi</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"""
        val docx = ByteArrayOutputStream().also { sortie ->
            ZipOutputStream(sortie).use { it.putNextEntry(ZipEntry("word/document.xml")); it.write(xml.toByteArray()) }
        }.toByteArray()
        val cellule = DocxImporter.parse(docx)!!.blocks.first { it.table != null }.table!!.rows[0][0]
        assertEquals("Lundi\nMardi", cellule)
    }
}

/** Un emplacement qui refuse l'écriture, et retient ce qu'on lui demande d'effacer. */
class EmplacementFerme : android.content.ContentProvider() {
    companion object { val effaces = mutableListOf<String>() }
    override fun onCreate() = true
    override fun openFile(uri: Uri, mode: String) = throw java.io.FileNotFoundException("hors ligne")
    override fun call(method: String, arg: String?, extras: android.os.Bundle?): android.os.Bundle? {
        if (method == "android:deleteDocument") effaces += extras.toString()
        return android.os.Bundle()
    }
    override fun query(uri: Uri, p: Array<String>?, s: String?, a: Array<String>?, o: String?) =
        android.database.MatrixCursor(arrayOf(android.provider.OpenableColumns.SIZE)).apply { addRow(arrayOf(5_000)) }
    override fun getType(uri: Uri) = "application/octet-stream"
    override fun insert(uri: Uri, v: android.content.ContentValues?): Uri? = null
    override fun delete(uri: Uri, s: String?, a: Array<String>?) = 0
    override fun update(uri: Uri, v: android.content.ContentValues?, s: String?, a: Array<String>?) = 0
}
