package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.net.ServerSocket
import java.util.concurrent.TimeUnit

/**
 * Menu « Styles » (1.27) dans un **vrai Chromium**, piloté par le protocole DevTools sans
 * Playwright (`src/test/resources/pilote-styles-cdp.js`) : vraies touches, vrais clics, sur le
 * vrai serveur Kotlin.
 *
 * Ce qu'aucun test HTTP ne voit : l'annulation de la page (« Effacer les styles » sur un bloc de
 * code = une seule étape), le Tab du bloc de code, la copie d'un texte en majuscules
 * d'affichage, et le second appui du Surligneur et de « Petit » dans une cellule.
 *
 * Il s'abstient, en le disant, sans Node 22+ (`NODE_BIN`, une application Electron convient :
 * `ELECTRON_RUN_AS_NODE`) ou sans Chromium (`CHROMIUM`, par exemple le `chrome-headless-shell`
 * de Playwright). Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class StylesNavigateurTest {

    private var serveur: HttpServer? = null

    @After
    fun tearDown() {
        serveur?.stop()
        serveur = null
    }

    @Test
    fun `Tab, Effacer en une annulation, copie en majuscules et styles d'une cellule`() {
        val pilote = File("src/test/resources/pilote-styles-cdp.js")
        assumeTrue("Pilote absent : ${pilote.path}", pilote.isFile)
        val node = System.getenv("NODE_BIN")?.let(::File)?.takeIf { it.isFile }
        assumeTrue("Node absent (NODE_BIN non défini)", node != null)
        val chromium = System.getenv("CHROMIUM")?.let(::File)?.takeIf { it.isFile }
        assumeTrue("Chromium absent (CHROMIUM non défini)", chromium != null)

        val app: Note36App = ApplicationProvider.getApplicationContext()
        val item = Item(
            type = ItemType.NOTE, title = "Styles", createdAt = 1, updatedAt = 1,
            blocks = listOf(
                Block(id = "code", text = "un\ndeux\ntrois", style = Block.STYLE_CODE, spans = listOf(StyleSpan(3, 7, bold = true))),
                Block(id = "sep", text = "entre"),
                Block(
                    id = "tab", type = BlockType.TABLE,
                    table = TableData(
                        rows = listOf(listOf("jaune", "b"), listOf("c", "d")), headerRow = false,
                        cellSpans = mapOf("0:0" to listOf(StyleSpan(0, 5, highlight = 10)))
                    )
                ),
                Block(id = "maj", text = "Normal ab cd", spans = listOf(StyleSpan(7, 9, majuscules = true))),
                Block(id = "fin", text = "fin", style = Block.STYLE_CODE),
            )
        )
        app.repository.upsert(item)
        val port = ServerSocket(0).use { it.localPort }
        val appairage = Pairing()
        val routeur = WebRouter(app, appairage)
        serveur = HttpServer(port) { routeur.traiter(it) }.also { it.start() }

        val processus = ProcessBuilder(node!!.absolutePath, pilote.absolutePath, port.toString(), appairage.code, chromium!!.absolutePath)
            .redirectErrorStream(true)
            .also { it.environment()["ELECTRON_RUN_AS_NODE"] = "1" }
            .start()
        val sortie = processus.inputStream.bufferedReader().readText()
        assertTrue("Le pilote n'a pas fini à temps", processus.waitFor(120, TimeUnit.SECONDS))
        println(sortie)
        fun ligne(cle: String) = sortie.lines().firstOrNull { it.startsWith("$cle: ") }?.removePrefix("$cle: ")

        assertEquals(sortie, "OK", ligne("FIN"))
        assertTrue("Aucune erreur de la page : $sortie", ligne("SOUCIS") == null)
        assertEquals("Tab dans un bloc de code : quatre espaces", "\"fin    \"", ligne("TAB"))
        // Curseur replié dans « deux » : tout le bloc de code perd son style, et son gras.
        assertEquals(
            "[[\"un\",\"\",\"code\"],[\"deux\",\"\",\"code\"],[\"trois\",\"\",\"code\"],[\"entre\",\"\",\"sep\"]," +
                "[\"Normal ab cd\",\"\",\"maj\"],[\"fin    \",\"code\",\"fin\"]]",
            ligne("EFFACE")
        )
        assertEquals("0", ligne("GRAS_APRES"))
        // Une seule annulation remet le bloc de code ET le gras.
        assertEquals(
            "[[\"un\",\"code\",\"code\"],[\"deux\",\"code\",\"code\"],[\"trois\",\"code\",\"code\"],[\"entre\",\"\",\"sep\"]," +
                "[\"Normal ab cd\",\"\",\"maj\"],[\"fin    \",\"code\",\"fin\"]]",
            ligne("ANNULE1")
        )
        assertEquals("1", ligne("GRAS_ANNULE1"))
        // Copie : le texte enregistré, sans saut de ligne entre les morceaux ; affiché en capitales.
        assertEquals("[\"mal ab cd\",\"uppercase\"]", ligne("COPIE"))
        assertEquals("\"a\"", ligne("COPIE2"))
        // Cellule surlignée : cochée, le second appui retire, le suivant remet ; Petit de même.
        assertEquals("[\"surligneur\"]", ligne("COCHE_CELLULE"))
        assertEquals("[]", ligne("CELLULE_SURLIGNEE"))
        assertTrue(sortie, ligne("CELLULE_RESURLIGNEE")!!.contains("\"highlight\":10"))
        assertTrue(sortie, ligne("CELLULE_PETIT")!!.contains("\"sizeStep\":-1"))
        assertTrue(sortie, ligne("CELLULE_PETIT2")!!.contains("\"sizeStep\":0"))

        // Et sur le téléphone, après l'annulation enregistrée : le bloc de code et son gras.
        val blocs = app.access.blocksOf(app.repository.find(item.id)!!)!!
        val code = blocs.first { it.id == "code" }
        assertEquals(Block.STYLE_CODE, code.style)
        assertTrue(code.spans.any { it.bold && it.start == 3 && it.end == 7 })
        assertEquals("fin    ", blocs.first { it.id == "fin" }.text)
    }
}
