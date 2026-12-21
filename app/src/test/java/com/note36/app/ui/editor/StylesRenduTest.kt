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
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.test.core.app.ApplicationProvider
import com.note36.app.data.Block
import com.note36.app.data.MenuStyles
import com.note36.app.data.PageWord
import com.note36.app.data.StyleSpan
import com.note36.app.data.TextStyles
import com.note36.app.ui.theme.Note36Zone
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Menu « Styles » (1.27, D-061) sur le téléphone, rendu pour de vrai : le menu du ruban, le code
 * en ligne, le bloc de code, le chapeau, les contrastes. Capture : `build/captures/styles.png`.
 * Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class StylesRenduTest {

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

    @androidx.compose.runtime.Composable
    private fun Ruban(etat: MenuStyles.EtatStyles, onStyle: (MenuStyles.Style) -> Unit) {
        RubanTelephone(
            style = null, nuit = false, mono = false,
            onAttribut = {}, onCouleur = {}, onTaille = {}, onTaillePt = {}, onSurligneur = {},
            alignement = null, onAligner = {}, onEffacer = {}, onListe = {}, onTrier = {},
            onTableau = {}, onImage = {}, onRechercher = {}, onNuit = {}, onMono = {},
            etatStyles = etat, onStyle = onStyle
        )
    }

    private fun capture(nom: String, hauteur: Int = 900) {
        val vue = compose.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, minOf(hauteur, vue.height), Bitmap.Config.ARGB_8888)
        vue.draw(android.graphics.Canvas(image))
        val sortie = File("build/captures/$nom.png").apply { parentFile?.mkdirs() }
        sortie.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun imageDeLaVue(): Bitmap {
        val vue = compose.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, vue.height, Bitmap.Config.ARGB_8888)
        vue.draw(android.graphics.Canvas(image))
        return image
    }

    private fun pixelsDe(image: Bitmap, couleur: Color, tolerance: Int = 3): Int {
        val voulu = couleur.toArgb()
        var n = 0
        for (y in 0 until image.height) for (x in 0 until image.width) {
            val p = image.getPixel(x, y)
            if (Math.abs(((p shr 16) and 0xFF) - ((voulu shr 16) and 0xFF)) <= tolerance &&
                Math.abs(((p shr 8) and 0xFF) - ((voulu shr 8) and 0xFF)) <= tolerance &&
                Math.abs((p and 0xFF) - (voulu and 0xFF)) <= tolerance
            ) n++
        }
        return n
    }

    private fun miseEnPage(texte: String): TextLayoutResult {
        val noeud = compose.onNodeWithText(texte).fetchSemanticsNode()
        val resultats = mutableListOf<TextLayoutResult>()
        noeud.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(resultats)
        return resultats.first()
    }

    @Test
    fun `menu Styles, les huit entrees, cochees si actives, et un second appui retire`() {
        var portions by mutableStateOf(emptyList<StyleSpan>())
        val texte = "lancer cargo test"
        val recus = mutableListOf<MenuStyles.Style>()
        compose.setContent {
            MaterialTheme {
                Surface {
                    Ruban(MenuStyles.etat(texte, portions, 7, 17, Block(id = "b", text = texte, spans = portions))) { style ->
                        recus += style
                        if (style == MenuStyles.Style.CODE_EN_LIGNE) portions = TextStyles.basculer(portions, 7, 17, com.note36.app.data.Attribut.CODE)
                    }
                }
            }
        }
        compose.onNodeWithText("Effacer les styles").assertDoesNotExist()
        compose.onNodeWithContentDescription("Styles").performClick()
        compose.waitForIdle()
        // Les huit entrées, chacune dessinée dans son style (son libellé est le texte du menu).
        MenuStyles.Style.entries.forEach { compose.onAllNodesWithText(it.libelle, substring = true, ignoreCase = true)[0].assertExists() }
        capture("styles-menu", 1400)
        compose.onNodeWithContentDescription("Code en ligne").performClick()
        compose.waitForIdle()
        assertEquals(listOf(StyleSpan(7, 17, code = true)), portions)
        // Rouvert : l'entrée est cochée ; un second appui retire le style.
        compose.onNodeWithContentDescription("Styles").performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Code en ligne (actif)").assertExists()
        compose.onNodeWithContentDescription("Code en ligne (actif)").performClick()
        compose.waitForIdle()
        assertTrue(portions.isEmpty())
        assertEquals(listOf(MenuStyles.Style.CODE_EN_LIGNE, MenuStyles.Style.CODE_EN_LIGNE), recus)
    }

    @Test
    fun `le ruban garde une seule rangee a 411 dp avec le bouton Styles`() {
        compose.setContent {
            MaterialTheme { Surface { Ruban(MenuStyles.EtatStyles()) {} } }
        }
        compose.waitForIdle()
        val styles = compose.onNodeWithContentDescription("Styles").fetchSemanticsNode().boundsInRoot
        val gras = compose.onNodeWithContentDescription("Gras").fetchSemanticsNode().boundsInRoot
        val densite = compose.activity.resources.displayMetrics.density
        // Même rangée : le ruban défile de côté, il ne passe jamais à la ligne.
        assertTrue("Styles en $styles, Gras en $gras", Math.abs(styles.center.y - gras.center.y) < 8 * densite)
        assertTrue(styles.height < 56 * densite)
    }

    @Test
    fun `code en ligne, fond gris arrondi derriere le seul code`() {
        val avecCode = Block(id = "a", text = "lancer cargo test puis relire", spans = listOf(StyleSpan(7, 17, code = true)))
        var bloc by mutableStateOf(avecCode)
        var fond = Color.Unspecified
        compose.setContent {
            MaterialTheme(colorScheme = lightColorScheme()) {
                Surface {
                    val couleurs = couleursPage(Color(0xFF26A69A))
                    fond = couleurs.fondCode
                    BlocPage(bloc, 1, editing = false, mono = false, couleurs = couleurs,
                        onChange = {}, onDelete = {}, onMove = {}, onRequestEdit = {}, onSelectionChange = { _, _, _ -> })
                }
            }
        }
        compose.waitForIdle()
        val avec = pixelsDe(imageDeLaVue(), fond)
        capture("styles-code-en-ligne", 400)
        // Le texte stocké n'a pas bougé, la chasse fixe est posée sur le seul code.
        val mise = miseEnPage("lancer cargo test puis relire")
        assertEquals("lancer cargo test puis relire", mise.layoutInput.text.text)
        val styles = mise.layoutInput.text.spanStyles
        assertTrue("$styles", styles.any { it.start == 7 && it.end == 17 && it.item.fontFamily == androidx.compose.ui.text.font.FontFamily.Monospace })
        bloc = avecCode.copy(spans = emptyList())
        compose.waitForIdle()
        val sans = pixelsDe(imageDeLaVue(), fond)
        assertTrue("fond du code : $avec pixels avec, $sans sans", avec > 500 && avec > 10 * (sans + 1))
    }

    @Test
    fun `bloc de code sans retour a la ligne, chapeau plus grand et secondaire, majuscules a l'affichage`() {
        val long = "let resultat = calculer(premier_argument, second_argument, troisieme_argument, quatrieme);"
        val blocs = listOf(
            Block(id = "h", text = "Une introduction", style = Block.STYLE_CHAPEAU),
            Block(id = "n", text = "Un paragraphe ordinaire"),
            Block(id = "c", text = long, style = Block.STYLE_CODE),
            Block(id = "p", text = "Normal : $long"),
            Block(id = "u", text = "lire straße", spans = listOf(StyleSpan(0, 11, majuscules = true)))
        )
        var couleurs: CouleursPage? = null
        compose.setContent {
            MaterialTheme(colorScheme = lightColorScheme()) {
                Surface {
                    Column {
                        couleurs = couleursPage(Color(0xFF26A69A))
                        blocs.forEach { b ->
                            BlocPage(b, 1, editing = false, mono = false, couleurs = couleurs!!,
                                onChange = {}, onDelete = {}, onMove = {}, onRequestEdit = {}, onSelectionChange = { _, _, _ -> })
                        }
                    }
                }
            }
        }
        compose.waitForIdle()
        capture("styles", 1200)
        assertEquals(1, miseEnPage(long).lineCount)
        assertTrue(miseEnPage("Normal : $long").lineCount > 1)
        val chapeau = miseEnPage("Une introduction").layoutInput.style
        val normal = miseEnPage("Un paragraphe ordinaire").layoutInput.style
        assertEquals(normal.fontSize.value + 8f / 3f, chapeau.fontSize.value, 0.05f)
        assertEquals(couleurs!!.secondaire, chapeau.color)
        // Majuscules : affichées en capitales, « ß » gardé, texte enregistré inchangé.
        compose.onNodeWithText("LIRE STRAßE").assertExists()
        assertEquals("lire straße", blocs.last().text)
        // La bande du bloc de code est dessinée.
        assertTrue(pixelsDe(imageDeLaVue(), couleurs!!.fondCode) > 2000)
    }

    @Test
    fun `contraste du code et du chapeau au moins 4,5 en clair, en sombre et en mode nuit force`() {
        val vus = mutableListOf<Pair<String, CouleursPage>>()
        compose.setContent {
            Column {
                MaterialTheme(colorScheme = lightColorScheme()) { vus += "clair M3" to couleursPage(Color.Red) }
                MaterialTheme(colorScheme = darkColorScheme()) { vus += "sombre M3" to couleursPage(Color.Red) }
                Note36Zone(sombre = false) { vus += "Note36Zone clair" to couleursPage(Color.Red) }
                Note36Zone(sombre = true) { vus += "Note36Zone nuit" to couleursPage(Color.Red) }
            }
        }
        compose.waitForIdle()
        assertTrue(vus.size >= 4)
        vus.forEach { (nom, c) ->
            assertTrue("$nom : texte sur fond du code", contraste(c.texte, c.fondCode) >= CONTRASTE_MIN)
            assertTrue("$nom : chapeau sur la feuille", contraste(c.secondaire, c.feuille) >= CONTRASTE_MIN)
            // Le fond du code se distingue bien de la feuille.
            assertTrue("$nom : fond du code visible", contraste(c.fondCode, c.feuille) > 1.05f)
        }
        // Un fond impossible à teinter assez peu ne descend pas sous la règle (garde-fou).
        val gris = fondCode(Color(0xFF777777), Color(0xFF000000))
        assertTrue(contraste(Color.Black, gris) >= 4.4f)
    }

    @Test
    fun `Entree dans un bloc de code, reste dedans, la derniere ligne vide en sort`() {
        var blocs by mutableStateOf(listOf(Block(id = "c", text = "let x = 1;\n", style = Block.STYLE_CODE)))
        var focus: Pair<String, Int>? = "c" to "let x = 1;\n".length
        compose.setContent {
            MaterialTheme {
                Surface {
                    Column {
                        val couleurs = couleursPage(Color(0xFF26A69A))
                        blocs.forEach { b ->
                            BlocPage(
                                b, 1, editing = true, mono = false, couleurs = couleurs,
                                onChange = { nouveau -> blocs = blocs.map { if (it.id == nouveau.id) nouveau else it } },
                                onDelete = {}, onMove = {}, onRequestEdit = {}, onSelectionChange = { _, _, _ -> },
                                focusOffset = focus?.takeIf { it.first == b.id }?.second,
                                onFocusServi = { focus = null },
                                onEntree = { position ->
                                    val r = PageWord.entreeDansStyle(blocs, b.id, position)
                                    if (r != null) blocs = r.first
                                    r != null
                                }
                            )
                        }
                    }
                }
            }
        }
        compose.waitForIdle()
        compose.onAllNodes(hasSetTextAction())[0].performTextInput("\n")
        compose.waitForIdle()
        assertEquals(listOf("let x = 1;", ""), blocs.map { it.text })
        assertEquals(listOf(Block.STYLE_CODE, null), blocs.map { it.style })
    }

    @Test
    fun `Entree au milieu d'un bloc de code y ajoute une ligne`() {
        var blocs by mutableStateOf(listOf(Block(id = "c", text = "ab", style = Block.STYLE_CODE)))
        var focus: Pair<String, Int>? = "c" to 1
        compose.setContent {
            MaterialTheme {
                Surface {
                    val couleurs = couleursPage(Color(0xFF26A69A))
                    val b = blocs.single()
                    BlocPage(
                        b, 1, editing = true, mono = false, couleurs = couleurs,
                        onChange = { nouveau -> blocs = listOf(nouveau) },
                        onDelete = {}, onMove = {}, onRequestEdit = {}, onSelectionChange = { _, _, _ -> },
                        focusOffset = focus?.second, onFocusServi = { focus = null },
                        onEntree = { position ->
                            val r = PageWord.entreeDansStyle(blocs, b.id, position)
                            if (r != null) blocs = r.first
                            r != null
                        }
                    )
                }
            }
        }
        compose.waitForIdle()
        compose.onAllNodes(hasSetTextAction())[0].performTextInput("\n")
        compose.waitForIdle()
        assertEquals("a\nb", blocs.single().text)
        assertEquals(Block.STYLE_CODE, blocs.single().style)
    }

    /** Un seul bloc éditable, curseur en [curseur] ; rend le bloc tel que la page le reçoit. */
    private fun blocSeul(depart: Block, curseur: Int): () -> Block {
        var bloc by mutableStateOf(depart)
        var focus: Int? = curseur
        compose.setContent {
            MaterialTheme {
                Surface {
                    BlocPage(
                        bloc, 1, editing = true, mono = false, couleurs = couleursPage(Color(0xFF26A69A)),
                        onChange = { bloc = it },
                        onDelete = {}, onMove = {}, onRequestEdit = {}, onSelectionChange = { _, _, _ -> },
                        focusOffset = focus, onFocusServi = { focus = null }
                    )
                }
            }
        }
        compose.waitForIdle()
        return { bloc }
    }

    @Test
    fun `Tab dans un bloc de code met quatre espaces, ailleurs une tabulation`() {
        val code = blocSeul(Block(id = "c", text = "si x:\n", style = Block.STYLE_CODE), "si x:\n".length)
        compose.onAllNodes(hasSetTextAction())[0].performTextInput("\t")
        compose.waitForIdle()
        compose.onAllNodes(hasSetTextAction())[0].performTextInput("y")
        compose.waitForIdle()
        assertEquals("si x:\n    y", code().text)
        assertEquals(Block.STYLE_CODE, code().style)
    }

    @Test
    fun `Tab dans un paragraphe ordinaire reste une tabulation, pas un tableau vide`() {
        // Avant la 1.27, une tabulation seule passait pour un tableau collé d'une ligne et deux
        // colonnes : le paragraphe ne la recevait pas.
        val texte = blocSeul(Block(id = "p", text = "ab"), 2)
        compose.onAllNodes(hasSetTextAction())[0].performTextInput("\t")
        compose.waitForIdle()
        assertEquals("ab\t", texte().text)
    }
}
