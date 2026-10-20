package com.note36.app.ui.editor

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import org.junit.Assert.assertTrue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.click
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.pressKey
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ApplicationProvider
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** La page de la vue Word du téléphone, rendue pour de vrai. Capture : `build/captures/page-word.png`. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PageWordRenduTest {

    private val compose = createAndroidComposeRule<ComponentActivity>()

    private val activiteDeTest = object : ExternalResource() {
        override fun before() {
            val app = ApplicationProvider.getApplicationContext<Application>()
            val composant = ComponentName(app, ComponentActivity::class.java)
            val paquets = shadowOf(app.packageManager)
            paquets.addActivityIfNotPresent(composant)
            paquets.addIntentFilterForActivity(
                composant,
                IntentFilter(Intent.ACTION_MAIN).apply { addCategory(Intent.CATEGORY_LAUNCHER) }
            )
        }
    }

    @get:Rule
    val regles: RuleChain = RuleChain.outerRule(activiteDeTest).around(compose)

    @Test
    fun `la page Word sans numeros de ligne garde puces et tableaux`() {
        val blocs = listOf(
            Block(
                id = "a", type = BlockType.TEXT,
                text = "# Projet Exemple — dossier\n\nApplication de métré et de devis de couverture ardoise, une ligne assez longue pour passer à la ligne.",
                spans = listOf(StyleSpan(0, 23, bold = true, colorIndex = 25))
            ),
            Block(id = "b", type = BlockType.BULLET, text = "les quantités\nla liste de commande"),
            Block(id = "c", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("Poste", "Qté"), listOf("Ardoises", "420"))))
        )
        compose.setContent {
            MaterialTheme {
                Surface {
                    Column {
                        RubanTelephone(
                            style = StyleSpan(0, 1, bold = true), nuit = false, mono = true,
                            onAttribut = {}, onCouleur = {}, onTaille = {}, onTaillePt = {}, onSurligneur = {},
                            alignement = null, onAligner = {}, onEffacer = {}, onListe = {}, onTrier = {},
                            onTableau = {}, onImage = {}, onRechercher = {}, onNuit = {}, onMono = {}
                        )
                        val couleurs = couleursPage(Color(0xFF26A69A))
                        val numeros = com.note36.app.data.PageWord.premiersNumeros(blocs)
                        blocs.forEachIndexed { i, b ->
                            BlocPage(
                                b, numeros[i], editing = true, mono = true, couleurs = couleurs,
                                onChange = {}, onDelete = {}, onMove = {}, onRequestEdit = {},
                                onSelectionChange = { _, _, _ -> }
                            )
                        }
                    }
                }
            }
        }
        compose.waitForIdle()
        // Plus de numéros de ligne sur le téléphone (1.16) ; les puces de la liste, elles, restent.
        listOf("1", "3", "6").forEach { compose.onNodeWithText(it).assertDoesNotExist() }
        compose.onAllNodesWithText("•").assertCountEquals(2)
        compose.onNodeWithContentDescription("Gras (actif)").assertExists()
        compose.onNodeWithContentDescription("Exposant").assertExists()
        compose.onNodeWithContentDescription("Aligner à gauche (actif)").assertExists()
        compose.onNodeWithContentDescription("Supprimer le tableau").assertExists()

        val vue = compose.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, 900, Bitmap.Config.ARGB_8888)
        vue.draw(android.graphics.Canvas(image))
        val sortie = File("build/captures/page-word.png").apply { parentFile?.mkdirs() }
        sortie.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun `l'image se redimensionne par ses coins`() {
        var recu: Block? = null
        val image = Block(
            id = "img", type = BlockType.IMAGE,
            image = com.note36.app.data.ImageRef(id = "absente", key = "", width = 4000, height = 3000)
        )
        compose.setContent {
            MaterialTheme {
                Surface {
                    ImageBlockView(block = image, editing = true, onChange = { recu = it }, onRequestEdit = {})
                }
            }
        }
        compose.waitForIdle()
        compose.onAllNodesWithContentDescription("Redimensionner l'image").assertCountEquals(4)
        // Coin bas-droit (le 4e) tiré de 150 px vers la gauche : l'image rétrécit.
        compose.onAllNodesWithContentDescription("Redimensionner l'image")[3].performTouchInput {
            down(center)
            moveBy(Offset(-50f, 0f))
            moveBy(Offset(-50f, 0f))
            moveBy(Offset(-50f, 0f))
            up()
        }
        compose.waitForIdle()
        // 1.22 : la largeur du téléphone, en fraction de l'écran. Image automatique = 411 dp (toute
        // la largeur), tirée de 150 px = 50 dp vers la gauche — moins le seuil de glissement.
        val fraction = recu?.image?.largeurTelephone ?: 0f
        assertTrue("fraction du téléphone : $fraction", fraction in 0.8f..0.95f)
        // La taille du navigateur n'est pas touchée.
        assertTrue(recu?.image?.largeurPc == 0)
    }

    @Test
    @OptIn(androidx.compose.ui.test.ExperimentalTestApi::class)
    fun `taper puis effacer dans une liste ne plante pas`() {
        // 1.17 : les puces se plaçaient d'après la mise en page précédente, plus courte → plantage.
        var bloc by androidx.compose.runtime.mutableStateOf(Block(id = "l", type = BlockType.BULLET, text = "fgh"))
        compose.setContent {
            MaterialTheme {
                Surface {
                    BlocPage(
                        bloc, 1, editing = true, mono = false, couleurs = couleursPage(Color(0xFF26A69A)),
                        onChange = { bloc = it }, onDelete = {}, onMove = {}, onRequestEdit = {},
                        onSelectionChange = { _, _, _ -> }
                    )
                }
            }
        }
        compose.waitForIdle()
        val champ = compose.onNode(androidx.compose.ui.test.hasSetTextAction())
        champ.performClick()
        champ.performTextInput("ij")
        compose.waitForIdle()
        champ.performTextInput("\nkl")
        compose.waitForIdle()
        assertTrue(bloc.text, bloc.text.contains("ij"))
        repeat(4) { champ.performKeyInput { pressKey(androidx.compose.ui.input.key.Key.Backspace) } }
        compose.waitForIdle()
        compose.onAllNodesWithText("•").fetchSemanticsNodes()
    }

    @Test
    fun `deux appuis choisissent une cellule, un appui etend le choix, Copier remplit le presse-papiers`() {
        val table = TableData(rows = listOf(listOf("BTS", "Note"), listOf("Alice Martin", "12"), listOf("Bruno", "15")))
        compose.setContent {
            MaterialTheme {
                Surface {
                    TableBlockEditor(table = table, editing = true, accent = Color(0xFF26A69A), onChange = {})
                }
            }
        }
        compose.waitForIdle()
        compose.onNodeWithText("Alice Martin").performTouchInput { doubleClick() }
        compose.waitForIdle()
        compose.onNodeWithText("1 cellule").assertExists()
        compose.onNodeWithText("15").performTouchInput { click() }
        compose.waitForIdle()
        compose.onNodeWithText("2 × 2").assertExists()
        compose.onNodeWithText("Copier").performClick()
        val presse = compose.activity.getSystemService(android.content.ClipboardManager::class.java)
        val clip = presse.primaryClip!!.getItemAt(0)
        assertTrue(clip.text.toString(), clip.text.toString() == "Alice Martin\t12\nBruno\t15")
        assertTrue(clip.htmlText.orEmpty(), clip.htmlText.orEmpty().startsWith("<table"))
        compose.onNodeWithText("Tout").performClick()
        compose.waitForIdle()
        // « 3 × 2 » : le bandeau du choix, et la taille du tableau affichée dessous.
        compose.onAllNodesWithText("3 × 2").assertCountEquals(2)
        compose.onNodeWithContentDescription("Fermer le choix de cellules").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Copier").assertDoesNotExist()
    }

    @Test
    fun `une liste surlignee et centree affiche son surligneur et sa puce pres du texte`() {
        val liste = Block(
            id = "l", type = BlockType.BULLET, text = "fgh\ngghj", alignement = "CENTRE",
            spans = listOf(StyleSpan(4, 8, highlight = 10))
        )
        compose.setContent {
            MaterialTheme {
                Surface {
                    BlocPage(
                        liste, 1, editing = true, mono = false, couleurs = couleursPage(Color(0xFF26A69A)),
                        onChange = {}, onDelete = {}, onMove = {}, onRequestEdit = {}, onSelectionChange = { _, _, _ -> }
                    )
                }
            }
        }
        compose.waitForIdle()
        val vue = compose.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, 300, Bitmap.Config.ARGB_8888)
        vue.draw(android.graphics.Canvas(image))
        File("build/captures/liste-surlignee.png").apply { parentFile?.mkdirs() }
            .outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        // Le surligneur (teinte 10, jaune) doit colorer des pixels de la 2e ligne.
        var jaunes = 0
        for (x in 0 until image.width step 2) for (y in 0 until image.height step 2) {
            val p = image.getPixel(x, y)
            val r = (p shr 16) and 0xFF; val g = (p shr 8) and 0xFF; val b = p and 0xFF
            if (r > 200 && g > 190 && b < 170) jaunes++
        }
        assertTrue("aucun pixel surligné trouvé", jaunes > 20)
    }
}
