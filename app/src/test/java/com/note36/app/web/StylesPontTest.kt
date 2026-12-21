package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
 * Menu « Styles » (1.27, D-061) depuis le navigateur, par de vraies requêtes HTTP : `/api/style`
 * calcule les portions (`basculer` = `code`, `mono`, `majuscules`) et les styles de paragraphe
 * (`paragraphe`) avec les règles du téléphone ; l'enregistrement de la page et la relecture de
 * la note gardent tout. Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class StylesPontTest {

    private lateinit var app: Note36App
    private lateinit var appairage: Pairing
    private var serveur: HttpServer? = null
    private var port = 0
    private var jeton = ""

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
        val item = Item(type = ItemType.NOTE, title = "Styles", createdAt = 1, updatedAt = 1, blocks = blocs.toList())
        app.repository.upsert(item)
        return item
    }

    private fun blocs(id: String): List<Block> = app.access.blocksOf(app.repository.find(id)!!)!!

    private fun style(corps: JSONObject): Int = post("/api/style", corps.toString()).first

    @Test
    fun `basculer code, mono et majuscules depuis le PC, second appui retire`() {
        val n = note(Block(id = "b", text = "lancer cargo test"))
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", "b").put("debut", 7).put("fin", 17).put("basculer", "code")))
        assertEquals(listOf(StyleSpan(7, 17, code = true)), blocs(n.id).single().spans)
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", "b").put("debut", 0).put("fin", 6).put("basculer", "mono")))
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", "b").put("debut", 0).put("fin", 6).put("basculer", "majuscules")))
        assertEquals(listOf(StyleSpan(0, 6, mono = true, majuscules = true), StyleSpan(7, 17, code = true)), blocs(n.id).single().spans)
        style(JSONObject().put("id", n.id).put("bloc", "b").put("debut", 7).put("fin", 17).put("basculer", "code"))
        assertTrue(blocs(n.id).single().spans.none { it.code })
        // « Effacer » retire aussi ces styles.
        style(JSONObject().put("id", n.id).put("bloc", "b").put("debut", 0).put("fin", 17).put("effacer", true))
        assertTrue(blocs(n.id).single().spans.isEmpty())
    }

    @Test
    fun `code en ligne dans une cellule de tableau`() {
        val n = note(Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("ls -l", "liste")))))
        val cellules = JSONArray().put(JSONObject().put("ligne", 0).put("colonne", 0))
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", "t").put("cellules", cellules).put("entiere", true).put("basculer", "code")))
        assertEquals(listOf(StyleSpan(0, 5, code = true)), blocs(n.id).single().table!!.spansAt(0, 0))
    }

    @Test
    fun `chapeau et bloc de code par paragraphe, avec les regles du telephone`() {
        val n = note(Block(id = "p", text = "un\ndeux\ntrois"), Block(id = "c", text = "x = 1", style = Block.STYLE_CODE))
        // Chapeau sur la ligne « deux » : le bloc est coupé.
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", "p").put("debut", 3).put("fin", 3).put("paragraphe", "chapeau")))
        assertEquals(listOf(null, Block.STYLE_CHAPEAU, null, Block.STYLE_CODE), blocs(n.id).map { it.style })
        // Bloc de code sur « trois » : il rejoint le bloc de code qui le suit.
        val trois = blocs(n.id)[2].id
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", trois).put("debut", 0).put("fin", 0).put("paragraphe", "code")))
        assertEquals(listOf("un", "deux", "trois\nx = 1"), blocs(n.id).map { it.text })
        assertTrue(blocs(n.id).last().estCode)
        // « aucun » : retiré (Effacer les styles).
        val chapeau = blocs(n.id)[1].id
        assertEquals(200, style(JSONObject().put("id", n.id).put("bloc", chapeau).put("debut", 0).put("fin", 0).put("paragraphe", "aucun")))
        assertEquals(listOf(null, null, Block.STYLE_CODE), blocs(n.id).map { it.style })
        // Valeur inconnue, tableau : refusés.
        assertEquals(400, style(JSONObject().put("id", n.id).put("bloc", chapeau).put("paragraphe", "encadre")))
        val t = note(Block(id = "t", type = BlockType.TABLE, table = TableData()))
        assertEquals(400, style(JSONObject().put("id", t.id).put("bloc", "t").put("paragraphe", "chapeau")))
    }

    @Test
    fun `la page enregistre et relit les styles sans rien perdre`() {
        val n = note(Block(id = "p", text = "x"))
        val envoyes = JSONArray()
            .put(JSONObject().put("id", "h").put("type", "TEXT").put("text", "Intro").put("spans", JSONArray()).put("style", "chapeau"))
            .put(
                JSONObject().put("id", "p").put("type", "TEXT").put("text", "lancer make").put(
                    "spans",
                    JSONArray().put(
                        JSONObject().put("start", 7).put("end", 11).put("colorIndex", JSONObject.NULL).put("sizeStep", 0)
                            .put("bold", false).put("code", true).put("mono", false).put("majuscules", false)
                    )
                )
            )
            .put(JSONObject().put("id", "f").put("type", "TEXT").put("text", "futur").put("spans", JSONArray()).put("style", "encadre"))
        val (statut, reponse) = post(
            "/api/note",
            JSONObject().put("id", n.id).put("titre", "Styles").put("base", app.repository.find(n.id)!!.updatedAt)
                .put("blocs", envoyes).put("portionsAJour", true).toString()
        )
        assertEquals(reponse, 200, statut)
        val relus = blocs(n.id)
        assertEquals(listOf(Block.STYLE_CHAPEAU, null, "encadre"), relus.map { it.style })
        assertEquals(listOf(StyleSpan(7, 11, code = true)), relus[1].spans)
        // Relu par la page : les champs y sont, écrits seulement quand ils comptent.
        val (_, texte) = get("/api/note?id=${n.id}")
        assertTrue(texte, texte.contains("\"style\":\"chapeau\""))
        assertTrue(texte, texte.contains("\"code\":true"))
        assertFalse(texte, texte.contains("\"mono\":false"))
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
