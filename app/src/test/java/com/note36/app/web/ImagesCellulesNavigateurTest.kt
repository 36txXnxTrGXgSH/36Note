package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.TableData
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.net.ServerSocket
import java.util.concurrent.TimeUnit

/**
 * Images dans les cellules (1.27, D-064) dans un **vrai Chromium**, piloté par le protocole
 * DevTools sans Playwright (`src/test/resources/pilote-images-cellules-cdp.js`) : vrai Ctrl+V
 * d'une image dans une cellule ouverte, vrais mouvements de souris sur le coin, vraie croix,
 * vrai Ctrl+Z, sur le vrai serveur Kotlin.
 *
 * Il s'abstient, en le disant, sans Node 22+ (`NODE_BIN`, une application Electron convient :
 * `ELECTRON_RUN_AS_NODE`) ou sans Chromium (`CHROMIUM`). Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ImagesCellulesNavigateurTest {

    private var serveur: HttpServer? = null

    @After
    fun tearDown() {
        serveur?.stop()
        serveur = null
    }

    @Test
    fun `coller une image dans une cellule, la redimensionner, la retirer puis l'annuler`() {
        val pilote = File("src/test/resources/pilote-images-cellules-cdp.js")
        assumeTrue("Pilote absent : ${pilote.path}", pilote.isFile)
        val node = System.getenv("NODE_BIN")?.let(::File)?.takeIf { it.isFile }
        assumeTrue("Node absent (NODE_BIN non défini)", node != null)
        val chromium = System.getenv("CHROMIUM")?.let(::File)?.takeIf { it.isFile }
        assumeTrue("Chromium absent (CHROMIUM non défini)", chromium != null)

        val app: Note36App = ApplicationProvider.getApplicationContext()
        val item = Item(
            type = ItemType.NOTE, title = "Inventaire", createdAt = 1, updatedAt = 1,
            blocks = listOf(
                Block(id = "avant", text = "Avant le tableau"),
                Block(
                    id = "tab", type = BlockType.TABLE,
                    table = TableData(rows = listOf(listOf("Objet", "Photo"), listOf("Lampe", "posée"), listOf("Vase", "")), headerRow = true)
                ),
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
        assertEquals("1:1", ligne("CHAMP"))
        assertEquals("Un seul collage : aucun bloc image en plus", "0", ligne("BLOCS_IMAGE"))
        assertEquals("[\"1:1\"]", ligne("COLLEE"))
        // Le fichier d'origine, à pleine résolution, relu par fetch en objet local.
        assertEquals("400x300", ligne("DIMENSIONS"))
        assertEquals("blob:", ligne("SOURCE"))
        assertEquals("Le texte de la cellule reste", "\"posée\"", ligne("TEXTE_GARDE"))
        val auto = ligne("LARGEUR_AUTO")!!.toInt()
        assertTrue("Automatique : jamais plus large que l'origine ($auto)", auto in 48..400)
        // Le coin : une largeur choisie, plus petite, enregistrée et affichée.
        val choisie = ligne("LARGEUR_PC")!!.toInt()
        // 120 px vers la gauche depuis la largeur automatique, à quelques pixels près : le bord
        // opposé reste fixe pendant le geste, même quand la colonne rétrécit avec l'image.
        assertTrue(sortie, choisie in (auto - 126)..(auto - 114))
        assertEquals(choisie.toString(), ligne("LARGEUR_AFFICHEE"))
        // La croix retire de la page (sans liste vide), Ctrl+Z rend l'image avec sa largeur.
        assertEquals("[0,false]", ligne("RETIREE"))
        // L'enregistrement automatique est passé avant l'annulation : le téléphone l'avait retirée.
        assertEquals("0", ligne("RETIREE_TELEPHONE"))
        assertEquals(choisie.toString(), ligne("RENDUE"))
        assertEquals("\"Avant le tableau!\"", ligne("PARAGRAPHE"))

        // Sur le téléphone : l'image est dans la cellule, avec sa clé, sa largeur du navigateur,
        // la taille d'origine, et le fichier chiffré existe.
        val relu = app.repository.find(item.id)!!
        val blocs = app.access.blocksOf(relu)!!
        assertEquals("Avant le tableau!", blocs.first { it.id == "avant" }.text)
        assertTrue("aucun bloc image", blocs.none { it.type == BlockType.IMAGE })
        val table = blocs.first { it.id == "tab" }.table!!
        assertEquals("posée", table.rows[1][1])
        val image = table.imagesAt(1, 1).single()
        assertEquals(choisie, image.largeurPc)
        assertEquals(400, image.width)
        assertEquals(300, image.height)
        assertTrue(image.key.isNotEmpty())
        assertEquals(listOf("1:1"), table.cellImages.keys.toList())
        assertEquals(listOf(image.id), relu.imageIds)
        assertNotNull(ImageStore.lireChiffre(app, image.id))
    }
}
