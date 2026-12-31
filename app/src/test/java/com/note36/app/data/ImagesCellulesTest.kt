package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.HtmlSupport
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.poserMotDePasse
import com.note36.app.widget.WidgetContent
import java.security.SecureRandom
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Images dans les cellules d'un tableau (1.27, décision D-064 partagée avec 36Note pour
 * Windows) : format, empreinte, structure du tableau, liste des images de la note, copie,
 * exports, notes protégées et ménage des fichiers. Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ImagesCellulesTest {

    private lateinit var app: Note36App
    private val lecteur = Json { ignoreUnknownKeys = true }

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
    }

    /** Une « image » : des octets quelconques, chiffrés avec leur propre clé, comme ImageStore. */
    private fun poserImage(contenu: String, id: String = "img-" + contenu.hashCode()): ImageRef {
        val cle = ByteArray(32).also { SecureRandom().nextBytes(it) }
        val reference = ImageRef(id = id, key = Crypto.b64(cle), mime = "image/png", width = 640, height = 480)
        ImageStore.fichier(app, reference.id).writeText(Crypto.encrypt(Crypto.keyFromBytes(cle), contenu.toByteArray()))
        return reference
    }

    private fun ecrit(item: Item): String = Empreinte.json.encodeToString(Item.serializer(), item)

    // ------------------------------------------------------------------ format

    /** Une note telle que l'écrirait le PC (mêmes conventions que `vecteurs-rust/image.json`). */
    private val notePc = """{"id":"d064-note","parentId":null,"type":"NOTE","title":"Inventaire","colorIndex":3,""" +
        """"createdAt":1766400000000,"updatedAt":1766400001000,"expiresAt":null,"blocks":[{"id":"t1","type":"TABLE",""" +
        """"text":"","table":{"rows":[["Objet","Photo"],["Lampe",""],["Vase","bleu"]],"headerRow":true,"cellSpans":{},""" +
        """"cellImages":{"1:1":[{"id":"11111111-2222-4333-8444-555555555555","key":"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",""" +
        """"mime":"image/png","width":1200,"height":900,"scale":1.0,"version":2,"largeurTelephone":0.4,"largeurPc":320},""" +
        """{"id":"66666666-7777-4888-8999-aaaaaaaaaaaa","key":"HyAhIiMkJSYnKCkqKywtLi8wMTIzNDU2Nzg5Ojs8PT4=","mime":"image/jpeg",""" +
        """"width":300,"height":200,"scale":1.0,"version":0,"largeurTelephone":0.0,"largeurPc":0,"alignement":"CENTRE"}],""" +
        """"2:1":[{"id":"bbbbbbbb-cccc-4ddd-8eee-ffffffffffff","key":"PwBAQUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVpbXF0=","mime":"image/webp",""" +
        """"width":80,"height":80,"scale":1.0,"version":0,"largeurTelephone":0.33333334,"largeurPc":0}]}},"spans":[],""" +
        """"image":null,"alignement":null}],"encrypted":null,"lockOwnerId":null,"lock":null,"pinned":false,"openedAt":0,""" +
        """"position":0,"imageIds":["11111111-2222-4333-8444-555555555555","66666666-7777-4888-8999-aaaaaaaaaaaa",""" +
        """"bbbbbbbb-cccc-4ddd-8eee-ffffffffffff"]}"""

    @Test
    fun `une note du PC avec des images de cellules se relit et se reecrit a l'identique`() {
        val item = lecteur.lireAvecInconnus(Item.serializer(), notePc)
        val table = item.blocks.single().table!!
        assertEquals(2, table.imagesAt(1, 1).size)
        assertEquals("ordre d'affichage gardé", "11111111-2222-4333-8444-555555555555", table.imagesAt(1, 1)[0].id)
        assertEquals(320, table.imagesAt(1, 1)[0].largeurPc)
        assertEquals(0.4f, table.imagesAt(1, 1)[0].largeurTelephone)
        // Un champ inconnu d'une image de cellule est gardé (FR-089), à sa place en fin d'objet.
        assertTrue(table.imagesAt(1, 1)[1].inconnus.containsKey("alignement"))
        assertEquals(notePc, ecrit(item))
        // La liste des images de la note est celle que tient le PC : lignes, colonnes, ordre.
        assertEquals(item.imageIds, idsDesImages(item.blocks))
        // Et l'empreinte ne bouge pas d'une réécriture à l'autre.
        val relu = lecteur.lireAvecInconnus(Item.serializer(), ecrit(item))
        assertEquals(Empreinte.de(item), Empreinte.de(relu))
    }

    @Test
    fun `une note sans images de cellules ne change pas d'un octet`() {
        val sans = notePc.replace(Regex(""","cellImages":\{.*?\]\}\}"""), "}")
            .replace(Regex(""""imageIds":\[[^]]*]"""), "\"imageIds\":[]")
        assertFalse(sans.contains("cellImages"))
        val item = lecteur.lireAvecInconnus(Item.serializer(), sans)
        assertEquals(sans, ecrit(item))
        assertTrue(idsDesImages(item.blocks).isEmpty())
        // Une table modifiée puis vidée de ses images n'écrit pas non plus de « cellImages ».
        val table = item.blocks.single().table!!
        val ref = ImageRef(id = "x", key = "k")
        val allerRetour = table.ajouterImage(1, 1, ref).retirerImage("x")
        assertTrue(allerRetour.cellImages.isEmpty())
        assertFalse(Empreinte.json.encodeToString(TableData.serializer(), allerRetour).contains("cellImages"))
        assertEquals(ecrit(item), ecrit(item.copy(blocks = listOf(item.blocks.single().copy(table = allerRetour)))))
        // Une cellule n'a jamais de liste vide.
        assertFalse(table.setCellImages(0, 0, emptyList()).cellImages.containsKey("0:0"))
    }

    @Test
    fun `empreinte, les largeurs du telephone d'une image de cellule sont des Float comme celle d'un bloc`() {
        val item = lecteur.lireAvecInconnus(Item.serializer(), notePc)
        val forme = Empreinte.formeCanonique(item)
        // 0.33333334 (Float) : écrit au plus court en Float, comme le PC (`f32`).
        assertTrue(forme, forme.contains("\"largeurTelephone\":0.33333334"))
        assertTrue(forme.contains("\"largeurTelephone\":0.4"))
        assertTrue(forme.contains("\"scale\":1,"))
        // Le même ImageRef pèse pareil dans un bloc image et dans une cellule.
        val ref = item.blocks.single().table!!.imagesAt(2, 1).single()
        val enBloc = Item(id = "b", blocks = listOf(Block(id = "i", type = BlockType.IMAGE, image = ref)))
        assertTrue(Empreinte.formeCanonique(enBloc).contains("\"largeurTelephone\":0.33333334"))
        // Changer une image de cellule change l'empreinte.
        val autre = item.copy(blocks = listOf(item.blocks.single().copy(table = item.blocks.single().table!!.modifierImage(ref.id) { it.copy(largeurPc = 99) })))
        assertNotEquals(Empreinte.de(item), Empreinte.de(autre))
    }

    // ------------------------------------------------------------------ structure

    @Test
    fun `inserer, supprimer et trier decalent les images avec les cellules`() {
        val a = ImageRef(id = "a", key = "k")
        val b = ImageRef(id = "b", key = "k")
        val table = TableData(rows = listOf(listOf("Titre", "T2"), listOf("z", ""), listOf("a", "")), headerRow = true)
            .ajouterImage(1, 1, a).ajouterImage(2, 0, b)
            .setCellSpans(1, 1, listOf(StyleSpan(0, 0, bold = true)))

        val ligne = table.insertRow(1)
        assertEquals(listOf(a), ligne.imagesAt(2, 1))
        assertEquals(listOf(b), ligne.imagesAt(3, 0))
        assertTrue(ligne.imagesAt(1, 1).isEmpty())

        val colonne = table.insertColumn(1)
        assertEquals(listOf(a), colonne.imagesAt(1, 2))
        assertEquals(listOf(b), colonne.imagesAt(2, 0))

        val sansLigne = table.removeRow(1)
        assertNull(sansLigne.trouverImage("a"))
        assertEquals(listOf(b), sansLigne.imagesAt(1, 0))

        val sansColonne = table.removeColumn(0)
        assertEquals(listOf(a), sansColonne.imagesAt(1, 0))
        assertNull(sansColonne.trouverImage("b"))

        // Tri : « a » passe devant « z », son image le suit.
        val trie = table.sortByColumn(0, ascending = true)
        assertEquals(listOf(b), trie.imagesAt(1, 0))
        assertEquals(listOf(a), trie.imagesAt(2, 1))

        // Modifier le texte d'une cellule ne touche pas à ses images.
        assertEquals(listOf(a), table.setCell(1, 1, "lampe").imagesAt(1, 1))
        // Ordre de la note : par ligne, puis colonne.
        assertEquals(listOf(a, b), table.toutesLesImages())
    }

    @Test
    fun `la liste des images de la note compte celles des cellules`() {
        val image = poserImage("bloc")
        val cellule = poserImage("cellule")
        val note = Item(type = ItemType.NOTE, title = "Album", blocks = listOf(Block(id = "t", text = "")))
        app.repository.upsert(note)
        val blocs = listOf(
            Block(id = "i", type = BlockType.IMAGE, image = image),
            Block(id = "tab", type = BlockType.TABLE, table = TableData().ajouterImage(0, 1, cellule))
        )
        app.access.stageBlocks(note.id, blocs)
        assertEquals(listOf(image.id, cellule.id), app.repository.find(note.id)!!.imageIds)

        // L'export .36note emporte donc aussi l'image de la cellule, chiffrée.
        val tout = app.repository.items.value
        val fichier = Exporter.toNote36(tout, Exporter.imagesPour(app, tout).toMap())
        assertTrue(fichier.contains(cellule.id))
        assertFalse(fichier.contains("cellule\""))
        val relus = Exporter.parseNote36(fichier, targetParentId = null)
        assertEquals(cellule, relus.first { it.title == "Album" }.blocks.first { it.type == BlockType.TABLE }.table!!.imagesAt(0, 1).single())
    }

    @Test
    fun `note protegee, aucune cle d'image de cellule en clair sur le disque`() {
        val reference = poserImage("photo-du-coffre")
        val vm = NotesViewModel(app)
        val coffre = vm.createFolder(null, "Coffre")!!
        assertTrue(vm.poserMotDePasse(coffre, "motdepasse36"))
        val noteId = vm.createNote(coffre, "Secret")!!
        val blocs = listOf(Block(id = "tab", type = BlockType.TABLE, table = TableData().ajouterImage(1, 0, reference)))
        vm.updateBlocks(noteId, blocs)
        vm.closeNote()

        // Ce que le dépôt écrit dans 36note.json (l'écriture elle-même part sur un autre fil).
        val disque = app.repository.json.encodeToString(Note36Document.serializer(), Note36Document(items = app.repository.items.value))
        assertFalse("La clé d'une image de cellule ne doit jamais apparaître en clair", disque.contains(reference.key))
        assertFalse(disque.contains("cellImages"))
        // Seul l'identifiant est hors du chiffré, comme pour un bloc image (le nombre d'images).
        assertEquals(listOf(reference.id), app.repository.find(noteId)!!.imageIds)
        // Le contenu chiffré se relit avec la clé du coffre, image comprise.
        assertEquals(reference, vm.blocksOf(app.repository.find(noteId)!!)!!.single().table!!.imagesAt(1, 0).single())
        assertEquals("photo-du-coffre", ImageStore.lire(app, reference)!!.toString(Charsets.UTF_8))
    }

    @Test
    fun `une image retiree d'une cellule n'est effacee qu'a la fermeture de la note`() {
        val gardee = poserImage("gardee")
        val retiree = poserImage("retiree")
        val vm = NotesViewModel(app)
        val noteId = vm.createNote(null, "Tableau")!!
        vm.openNote(noteId)
        val table = TableData().ajouterImage(0, 0, gardee).ajouterImage(1, 1, retiree)
        vm.updateBlocks(noteId, listOf(Block(id = "tab", type = BlockType.TABLE, table = table)))
        vm.updateBlocks(noteId, listOf(Block(id = "tab", type = BlockType.TABLE, table = table.retirerImage(retiree.id))))
        // Encore là : l'annulation doit pouvoir la rendre.
        assertNotNull(ImageStore.lireChiffre(app, retiree.id))
        vm.closeNote()
        assertNull("Plus citée par la note : effacée à la fermeture", ImageStore.lireChiffre(app, retiree.id))
        assertNotNull(ImageStore.lireChiffre(app, gardee.id))
    }

    @Test
    fun `une image encore citee par une autre note n'est jamais effacee`() {
        // Une sauvegarde .36note importée deux fois : deux notes, les mêmes identifiants d'images.
        val partagee = poserImage("partagee")
        val vm = NotesViewModel(app)
        val premiere = vm.createNote(null, "Premiere")!!
        val seconde = vm.createNote(null, "Seconde")!!
        val avec = listOf(Block(id = "tab", type = BlockType.TABLE, table = TableData().ajouterImage(0, 0, partagee)))
        vm.updateBlocks(seconde, avec)
        vm.closeNote()
        vm.openNote(premiere)
        vm.updateBlocks(premiere, avec)
        vm.updateBlocks(premiere, listOf(Block(id = "tab", type = BlockType.TABLE, table = TableData())))
        vm.closeNote()
        assertNotNull("Citée par la seconde note : gardée", ImageStore.lireChiffre(app, partagee.id))
        // Supprimer une note qui la cite ne l'efface pas non plus, tant que l'autre la cite.
        vm.updateBlocks(premiere, avec)
        vm.closeNote()
        vm.delete(premiere)
        assertNotNull(ImageStore.lireChiffre(app, partagee.id))
        vm.delete(seconde)
        assertNull("Plus personne ne la cite", ImageStore.lireChiffre(app, partagee.id))
    }

    @Test
    fun `annuler avant de fermer rend l'image, son fichier reste`() {
        val image = poserImage("annulee")
        val vm = NotesViewModel(app)
        val noteId = vm.createNote(null, "Tableau")!!
        vm.openNote(noteId)
        val avec = listOf(Block(id = "tab", type = BlockType.TABLE, table = TableData().ajouterImage(0, 0, image)))
        vm.updateBlocks(noteId, avec)
        vm.updateBlocks(noteId, listOf(Block(id = "tab", type = BlockType.TABLE, table = TableData())))
        vm.updateBlocks(noteId, avec) // annuler
        vm.closeNote()
        assertNotNull(ImageStore.lireChiffre(app, image.id))
    }

    // ------------------------------------------------------------------ copie

    @Test
    fun `copier des cellules emporte leurs images, coller en fait des copies independantes`() {
        val original = poserImage("photo-copiee")
        val table = TableData(rows = listOf(listOf("a", "b"), listOf("c", "d")), headerRow = false)
            .ajouterImage(0, 1, original).ajouterImage(1, 1, ImageRef(id = "cible", key = "k"))
        val sous = CopieTableau.extraire(table, CopieTableau.Rectangle(0, 1, 0, 1))
        assertEquals(listOf(original), sous.imagesAt(0, 0))
        CopieTableau.retenir(sous, protegee = false)
        assertEquals(sous, CopieTableau.copieCorrespondant("b\n"))
        assertNull(CopieTableau.copieCorrespondant("autre chose"))

        val copie = ImageStore.dupliquer(app, original)!!
        assertNotEquals("un nouveau fichier", original.id, copie.id)
        assertNotEquals("avec sa propre clé", original.key, copie.key)
        assertEquals(original.width, copie.width)
        assertEquals("photo-copiee", ImageStore.lire(app, copie)!!.toString(Charsets.UTF_8))

        val (collee, remplacees) = CopieTableau.collerTableau(table, 1, 1, sous.copy(cellImages = mapOf("0:0" to listOf(copie))))
        assertEquals("b", collee.rows[1][1])
        assertEquals(listOf(copie), collee.imagesAt(1, 1))
        assertEquals(listOf("cible"), remplacees.map { it.id })
        assertEquals(listOf(original), collee.imagesAt(0, 1))
        // Le collage de texte ordinaire ne touche pas aux images des cases.
        assertEquals(listOf(original), CopieTableau.coller(table, 0, 0, listOf(listOf("x", "y"))).imagesAt(0, 1))
    }

    // ------------------------------------------------------------------ exports, widget, recherche

    @Test
    fun `exports, l'image d'une cellule se signale comme les autres images`() {
        val table = TableData(rows = listOf(listOf("Objet", "Photo"), listOf("Lampe", "")), headerRow = true)
            .ajouterImage(1, 1, ImageRef(id = "a", key = "k")).ajouterImage(1, 0, ImageRef(id = "b", key = "k"))
        val blocs = listOf(Block(id = "t", type = BlockType.TABLE, table = table))

        val markdown = Exporter.blocksToMarkdown(blocs)
        assertTrue(markdown, markdown.contains("| Lampe *(image : Image)* | *(image : Image)* |"))
        assertFalse("Pas de lien vers un fichier absent", markdown.contains("]("))
        val html = HtmlSupport.blocksToHtmlBody(blocs)
        assertTrue(html, html.contains("<td>Lampe <em>[image]</em></td><td><em>[image]</em></td>"))
        assertTrue(Exporter.blocksToKeepText(blocs).contains("Lampe 🖼"))

        // Sans image, les exports d'avant la 1.27 ne changent pas (espaces des cellules compris).
        val nue = listOf(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf(" a ", "b")), headerRow = false)))
        assertTrue(Exporter.blocksToMarkdown(nue).contains("|  a  | b |"))

        // Le widget montre le tableau sans planter.
        assertTrue(WidgetContent.lines(blocs).isNotEmpty())
    }

    @Test
    fun `ordre des images comme le PC, ordre de la note, cles en nombres, cle illisible ou negative ignoree`() {
        fun ref(id: String) = ImageRef(id = id, key = "k")
        val table = TableData(
            rows = List(11) { listOf("", "") },
            cellImages = linkedMapOf(
                "10:0" to listOf(ref("dix")),
                "illisible" to listOf(ref("perdue")),
                "-1:0" to listOf(ref("negative")),
                "2:1" to listOf(ref("deux-a"), ref("deux-b")),
                "02:1" to listOf(ref("zero-deux"))
            )
        )
        val blocs = listOf(
            Block(id = "t", type = BlockType.TABLE, table = table),
            Block(id = "i", type = BlockType.IMAGE, image = ref("bloc"))
        )
        // « 02:1 » et « 2:1 » désignent la même cellule : l'ordre du texte, comme la BTreeMap du PC.
        assertEquals(listOf("zero-deux", "deux-a", "deux-b", "dix", "bloc"), idsDesImages(blocs))
    }
}
