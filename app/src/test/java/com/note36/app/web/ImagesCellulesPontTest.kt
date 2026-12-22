package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.TableData
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.DataOutputStream
import java.net.HttpURLConnection
import java.net.ServerSocket
import java.net.URL

/**
 * Images dans les cellules depuis le navigateur (1.27, D-064), par de vraies requêtes HTTP :
 * `POST /api/image` avec `bloc`/`ligne`/`colonne`, lecture par `image`, taille et rotation par
 * `image`, et l'enregistrement de la page qui ne peut ni inventer ni détourner une image.
 * Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ImagesCellulesPontTest {

    private lateinit var app: Note36App
    private lateinit var appairage: Pairing
    private var serveur: HttpServer? = null
    private var port = 0
    private var jeton = ""

    /** Le plus petit JPEG valide : 1×1 pixel (le même que `PontWebTest`). */
    private val jpeg1x1 =
        "/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRof" +
            "Hh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAAB" +
            "AAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AKp//2Q=="

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
        port = ServerSocket(0).use { it.localPort }
        appairage = Pairing()
        val routeur = WebRouter(app, appairage)
        serveur = HttpServer(port) { routeur.traiter(it) }.also { it.start() }
        jeton = appairage.appairer(appairage.code, "PC test").orEmpty()
        assertTrue(jeton.isNotEmpty())
    }

    @After
    fun tearDown() {
        serveur?.stop()
        serveur = null
    }

    private fun note(vararg blocs: Block): Item {
        val item = Item(type = ItemType.NOTE, title = "Inventaire", createdAt = 1, updatedAt = 1, blocks = blocs.toList())
        app.repository.upsert(item)
        return item
    }

    private fun tableau(id: String): TableData = app.access.blocksOf(app.repository.find(id)!!)!!.first { it.type == BlockType.TABLE }.table!!

    private fun envoyer(n: Item, ligne: Int, colonne: Int, bloc: String = "t"): Pair<Int, String> = post(
        "/api/image",
        JSONObject().put("id", n.id).put("bloc", bloc).put("ligne", ligne).put("colonne", colonne).put("donnees", jpeg1x1).toString()
    )

    @Test
    fun `une image envoyee va dans la cellule, se relit, se redimensionne et pivote`() {
        val n = note(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("Objet", "Photo"), listOf("Lampe", "")))))
        val (statut, corps) = envoyer(n, 1, 1)
        assertEquals(corps, 200, statut)
        val reponse = JSONObject(corps)
        val id = reponse.getString("image")
        // La date renvoyée évite le 409 de l'enregistrement suivant de la page.
        assertEquals(app.repository.find(n.id)!!.updatedAt, reponse.getLong("modifie"))
        assertEquals(listOf(id), tableau(n.id).imagesAt(1, 1).map { it.id })
        assertEquals(listOf(id), app.repository.find(n.id)!!.imageIds)
        assertNotNull(ImageStore.lireChiffre(app, id))
        // Aucun bloc ajouté : l'image est dans la cellule.
        assertEquals(1, app.access.blocksOf(app.repository.find(n.id)!!)!!.size)

        // Lecture par la page : le JPEG d'origine, déchiffré.
        val (lu, _) = get("/api/image?note=${n.id}&bloc=t&image=$id")
        assertEquals(200, lu)
        assertEquals(404, get("/api/image?note=${n.id}&bloc=t&image=inconnue").first)

        // Largeur du navigateur, puis rotation, chacune avec sa date.
        val (taille, tailleCorps) = post("/api/image-taille", JSONObject().put("id", n.id).put("bloc", "t").put("image", id).put("largeurPc", 260).toString())
        assertEquals(tailleCorps, 200, taille)
        assertEquals(260, tableau(n.id).imagesAt(1, 1).single().largeurPc)
        assertTrue(JSONObject(tailleCorps).has("modifie"))
        assertEquals(404, post("/api/image-taille", JSONObject().put("id", n.id).put("bloc", "t").put("image", "autre").put("largeurPc", 260).toString()).first)
    }

    @Test
    fun `cellule hors du tableau, bloc qui n'est pas un tableau, rien n'est pose`() {
        val n = note(Block(id = "t", type = BlockType.TABLE, table = TableData()), Block(id = "p", text = "texte"))
        val avant = app.filesDir.resolve("images").list()?.size ?: 0
        assertEquals(400, envoyer(n, 5, 0).first)
        assertEquals(400, envoyer(n, 0, 0, bloc = "p").first)
        assertEquals(404, envoyer(n, 0, 0, bloc = "absent").first)
        assertEquals("aucun fichier orphelin", avant, app.filesDir.resolve("images").list()?.size ?: 0)
        assertTrue(tableau(n.id).cellImages.isEmpty())
    }

    @Test
    fun `l'enregistrement de la page garde les images connues et refuse les autres`() {
        val n = note(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("a", "b")), headerRow = false)))
        val id = JSONObject(envoyer(n, 0, 1).second).getString("image")
        val connue = tableau(n.id).imagesAt(0, 1).single()

        // La page renvoie la note telle qu'elle l'a reçue, plus une image inventée (clé bricolée).
        val json = Json { encodeDefaults = true }
        val inventee = ImageRef(id = "00000000-0000-4000-8000-000000000000", key = "AAAA")
        val table = TableData(rows = listOf(listOf("a", "b")), headerRow = false)
            .ajouterImage(0, 1, connue.copy(key = "AAAA", width = 1, largeurPc = 300))
            .ajouterImage(0, 0, inventee)
        val blocs = JSONArray(json.encodeToString(ListSerializer(Block.serializer()), listOf(Block(id = "t", type = BlockType.TABLE, table = table))))
        val (statut, corps) = post(
            "/api/note",
            JSONObject().put("id", n.id).put("base", app.repository.find(n.id)!!.updatedAt).put("blocs", blocs).put("portionsAJour", true).toString()
        )
        assertEquals(corps, 200, statut)
        val relue = tableau(n.id)
        // L'image connue garde SA clé ; seule la largeur du navigateur vient de la page.
        assertEquals(connue.copy(largeurPc = 300), relue.imagesAt(0, 1).single())
        assertTrue("une image inventée ne s'installe pas", relue.imagesAt(0, 0).isEmpty())
        assertEquals(listOf(id), app.repository.find(n.id)!!.imageIds)

        // Retirer l'image dans la page puis enregistrer : la cellule n'a plus d'entrée.
        val vide = JSONArray(json.encodeToString(ListSerializer(Block.serializer()), listOf(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("a", "b")), headerRow = false)))))
        assertEquals(200, post("/api/note", JSONObject().put("id", n.id).put("base", app.repository.find(n.id)!!.updatedAt).put("blocs", vide).put("portionsAJour", true).toString()).first)
        assertTrue(tableau(n.id).cellImages.isEmpty())
        assertTrue(app.repository.find(n.id)!!.imageIds.isEmpty())

        // Ctrl+Z dans la page APRÈS l'enregistrement automatique : l'image rendue se relit et
        // s'enregistre de nouveau, avec la référence du téléphone (pas la clé envoyée).
        assertEquals(200, get("/api/image?note=${n.id}&bloc=t&image=$id").first)
        val rendue = JSONArray(json.encodeToString(ListSerializer(Block.serializer()), listOf(Block(id = "t", type = BlockType.TABLE,
            table = TableData(rows = listOf(listOf("a", "b")), headerRow = false).ajouterImage(0, 1, connue.copy(key = "AAAA", largeurPc = 200))))))
        assertEquals(200, post("/api/note", JSONObject().put("id", n.id).put("base", app.repository.find(n.id)!!.updatedAt).put("blocs", rendue).put("portionsAJour", true).toString()).first)
        assertEquals(connue.copy(largeurPc = 200), tableau(n.id).imagesAt(0, 1).single())
        assertEquals(listOf(id), app.repository.find(n.id)!!.imageIds)

        // Une autre note ne peut pas s'approprier cette image, même retirée de la première.
        val autre = note(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("a", "b")), headerRow = false)))
        assertEquals(200, post("/api/note", JSONObject().put("id", autre.id).put("base", app.repository.find(autre.id)!!.updatedAt).put("blocs", rendue).put("portionsAJour", true).toString()).first)
        assertTrue(tableau(autre.id).cellImages.isEmpty())
        assertEquals(404, get("/api/image?note=${autre.id}&bloc=t&image=$id").first)
    }

    @Test
    fun `inserer une ligne depuis le navigateur deplace l'image avec sa cellule`() {
        val n = note(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("Titre", "T2"), listOf("x", "y")), headerRow = true)))
        val id = JSONObject(envoyer(n, 1, 1).second).getString("image")
        assertEquals(200, post("/api/tableau", JSONObject().put("id", n.id).put("bloc", "t").put("operation", "insererLigne").put("index", 1).toString()).first)
        assertEquals(listOf(id), tableau(n.id).imagesAt(2, 1).map { it.id })
        assertTrue(tableau(n.id).imagesAt(1, 1).isEmpty())
    }

    @Test
    fun `une note protegee fermee ne livre pas l'image d'une cellule`() {
        val (info, cle) = com.note36.app.data.Crypto.createLock("motdepasse36")
        val coffre = Item(type = ItemType.FOLDER, title = "Coffre")
        app.repository.upsert(coffre.copy(lock = info, lockOwnerId = coffre.id))
        val reference = ImageRef(id = "11111111-2222-4333-8444-555555555555", key = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=")
        val blocs = listOf(Block(id = "t", type = BlockType.TABLE, table = TableData().ajouterImage(0, 0, reference)))
        val protegee = Item(
            parentId = coffre.id, type = ItemType.NOTE, title = "Secret", lockOwnerId = coffre.id,
            encrypted = app.access.encodeBlocks(cle, blocs), imageIds = listOf(reference.id)
        )
        app.repository.upsert(protegee)
        app.access.closeAll()
        assertEquals(423, get("/api/image?note=${protegee.id}&bloc=t&image=${reference.id}").first)
        assertEquals(423, envoyer(protegee, 0, 0).first)
    }

    private fun get(chemin: String): Pair<Int, String> {
        val connexion = URL("http://127.0.0.1:$port$chemin").openConnection() as HttpURLConnection
        connexion.setRequestProperty("X-36-Jeton", jeton)
        return lire(connexion)
    }

    private fun post(chemin: String, corps: String): Pair<Int, String> {
        val connexion = URL("http://127.0.0.1:$port$chemin").openConnection() as HttpURLConnection
        connexion.requestMethod = "POST"
        connexion.doOutput = true
        connexion.setRequestProperty("Content-Type", "application/json")
        connexion.setRequestProperty("X-36-Jeton", jeton)
        val octets = corps.toByteArray(Charsets.UTF_8)
        connexion.setRequestProperty("Content-Length", octets.size.toString())
        DataOutputStream(connexion.outputStream).use { it.write(octets) }
        return lire(connexion)
    }

    private fun lire(connexion: HttpURLConnection): Pair<Int, String> {
        val statut = connexion.responseCode
        val flux = if (statut in 200..299) connexion.inputStream else connexion.errorStream
        val texte = flux?.use { String(it.readBytes(), Charsets.UTF_8) }.orEmpty()
        connexion.disconnect()
        return statut to texte
    }
}
