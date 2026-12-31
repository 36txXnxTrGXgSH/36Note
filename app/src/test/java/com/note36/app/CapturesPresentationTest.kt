package com.note36.app

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Shader
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.click
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageStore
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import com.note36.app.data.ThemeMode
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.poserMotDePasse
import java.io.ByteArrayOutputStream
import java.io.File
import org.junit.Assume
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Les captures d'écran de la page de présentation, dessinées depuis la vraie application.
 *
 * ⚠️ **Hors de la suite ordinaire** : elles ne tournent que si `NOTE36_CAPTURES` désigne le
 * dossier de sortie. Elles ne vérifient rien ; elles fabriquent des images à partir de notes
 * **entièrement inventées** — une page publique ne doit montrer les notes de personne.
 *
 * ```
 * NOTE36_CAPTURES=/chemin/sortie ./gradlew testDebugUnitTest --tests "*CapturesPresentationTest"
 * ```
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w400dp-h860dp-xxhdpi")
class CapturesPresentationTest {

    @get:Rule
    val compose = createEmptyComposeRule()

    private val sortie = File(System.getenv("NOTE36_CAPTURES") ?: "build/captures-presentation")
    private val app get() = ApplicationProvider.getApplicationContext<Note36App>()

    @Before
    fun preparer() {
        Assume.assumeTrue("captures non demandées", System.getenv("NOTE36_CAPTURES") != null)
        sortie.mkdirs()
        app.settings.setThemeMode(ThemeMode.DARK)
        app.settings.setDynamicColor(false)
        app.settings.setWordMono(false)
    }

    // ------------------------------------------------------------------ les notes inventées

    private class Ids(
        val travail: String, val reunion: String, val commandes: String,
        val voyages: String, val carnet: String, val coffre: String
    )

    private fun remplir(vm: NotesViewModel): Ids {
        val heure = 3_600_000L
        val coffre = vm.createFolder(null, "Coffre", colorIndex = 3)!!
        val voyages = vm.createFolder(null, "Voyages", colorIndex = 11)!!
        val maison = vm.createFolder(null, "Maison", colorIndex = 8)!!
        val travail = vm.createFolder(null, "Travail", colorIndex = 5)!!
        listOf("Planning de l'équipe", "Compte rendu du 3 octobre").forEach { vm.createNote(travail, it, colorIndex = 5) }
        vm.createNote(maison, "Travaux de la cuisine", colorIndex = 8)

        val courses = vm.createNote(null, "Liste de courses", colorIndex = 10)!!
        vm.updateBlocks(courses, listOf(Block(type = BlockType.BULLET, text = "Pommes\nFarine\nBeurre doux\nCannelle")))
        vm.togglePinned(courses)
        val idees = vm.createNote(null, "Idées cadeaux", colorIndex = 2)!!
        vm.updateBlocks(idees, listOf(Block(type = BlockType.TEXT, text = "Un carnet de croquis pour Léa, un jeu de société pour la soirée de samedi.")))
        val recette = vm.createNote(null, "Recette — tarte aux pommes", colorIndex = 1, expiresAt = System.currentTimeMillis() + 72 * heure)!!
        vm.updateBlocks(recette, listOf(Block(type = BlockType.NUMBERED, text = "Étaler la pâte\nDisposer les pommes\nCuire 35 minutes à 180 °C")))

        val reunion = vm.createNote(travail, "Réunion du lundi", colorIndex = 5)!!
        val titre = "Réunion du lundi — ordre du jour"
        val note = "À retenir : la livraison est avancée au 12 novembre."
        vm.updateBlocks(reunion, listOf(
            Block(type = BlockType.TEXT, text = titre, spans = listOf(StyleSpan(0, titre.length, colorIndex = 5, bold = true, taillePt = 18))),
            Block(type = BlockType.NUMBERED, text = "Point sur le planning\nBudget du trimestre\nQuestions diverses"),
            Block(type = BlockType.TEXT, text = note, spans = listOf(
                StyleSpan(0, 11, bold = true),
                StyleSpan(36, note.length - 1, highlight = 10)
            )),
            Block(type = BlockType.BULLET, text = "Envoyer le compte rendu\nRelancer le fournisseur\nRéserver la salle B",
                spans = listOf(StyleSpan(24, 47, italic = true, colorIndex = 14))),
            Block(type = BlockType.TEXT, text = "Prochaine réunion : lundi 9 h, salle B.", alignement = "CENTRE",
                spans = listOf(StyleSpan(0, 18, underline = true)))
        ))

        val commandes = vm.createNote(travail, "Suivi des commandes", colorIndex = 6)!!
        vm.updateBlocks(commandes, listOf(
            Block(type = BlockType.TEXT, text = "Commandes de la semaine", spans = listOf(StyleSpan(0, 23, bold = true))),
            Block(type = BlockType.TABLE, table = TableData(
                rows = listOf(
                    listOf("Article", "Qté", "Statut"),
                    listOf("Papier A4", "12", "Livré"),
                    listOf("Cartouches", "4", "En cours"),
                    listOf("Classeurs", "20", "Livré"),
                    listOf("Agrafeuse", "2", "À commander"),
                    listOf("Post-it", "30", "En cours")
                ),
                headerRow = true,
                cellSpans = mapOf(
                    "1:2" to listOf(StyleSpan(0, 5, colorIndex = 8)),
                    "2:2" to listOf(StyleSpan(0, 8, colorIndex = 11)),
                    "3:2" to listOf(StyleSpan(0, 5, colorIndex = 8)),
                    "4:2" to listOf(StyleSpan(0, 11, colorIndex = 1, bold = true)),
                    "5:2" to listOf(StyleSpan(0, 8, colorIndex = 11))
                )
            )),
            Block(type = BlockType.TEXT, text = "Total : 68 articles.")
        ))

        val carnet = vm.createNote(voyages, "Carnet de Lisbonne", colorIndex = 11)!!
        val image = ImageStore.enregistrerOctets(app, paysage())!!
        vm.updateBlocks(carnet, listOf(
            Block(type = BlockType.TEXT, text = "Jour 2 — Belém et les bords du Tage",
                spans = listOf(StyleSpan(0, 6, bold = true, colorIndex = 11))),
            Block(type = BlockType.IMAGE, image = image, alignement = "CENTRE"),
            Block(type = BlockType.TEXT, text = "Pastéis de nata à 10 h, tramway 15 jusqu'au monastère, coucher de soleil sur le fleuve.")
        ))
        vm.createNote(voyages, "Valise — à ne pas oublier", colorIndex = 11)

        vm.createNote(coffre, "Codes du portail", colorIndex = 3)
        vm.poserMotDePasse(coffre, "exemple-de-mot-de-passe")
        vm.relockAll()
        vm.flush()
        return Ids(travail, reunion, commandes, voyages, carnet, coffre)
    }

    /** Une photo inventée : ciel au couchant, soleil, collines et fleuve. */
    private fun paysage(): ByteArray {
        val l = 1600
        val h = 900
        val image = Bitmap.createBitmap(l, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(image)
        val p = Paint(Paint.ANTI_ALIAS_FLAG)
        p.shader = LinearGradient(0f, 0f, 0f, h * 0.65f, intArrayOf(0xFF2B2F77.toInt(), 0xFFE8735A.toInt(), 0xFFFFC870.toInt()), null, Shader.TileMode.CLAMP)
        c.drawRect(0f, 0f, l.toFloat(), h.toFloat(), p)
        p.shader = RadialGradient(l * 0.62f, h * 0.52f, 160f, intArrayOf(0xFFFFF4D0.toInt(), 0x00FFF4D0), null, Shader.TileMode.CLAMP)
        c.drawCircle(l * 0.62f, h * 0.52f, 160f, p)
        p.shader = null
        fun colline(couleur: Int, base: Float, amplitude: Float, phase: Float) {
            p.color = couleur
            val chemin = Path().apply {
                moveTo(0f, h.toFloat())
                var x = 0f
                while (x <= l) {
                    lineTo(x, base + amplitude * kotlin.math.sin(x / 210f + phase).toFloat())
                    x += 20f
                }
                lineTo(l.toFloat(), h.toFloat())
                close()
            }
            c.drawPath(chemin, p)
        }
        colline(0xFF5B3A5E.toInt(), h * 0.62f, 26f, 0.4f)
        colline(0xFF3A2A48.toInt(), h * 0.70f, 34f, 2.1f)
        p.shader = LinearGradient(0f, h * 0.78f, 0f, h.toFloat(), intArrayOf(0xFF2E4A7A.toInt(), 0xFF142338.toInt()), null, Shader.TileMode.CLAMP)
        c.drawRect(0f, h * 0.78f, l.toFloat(), h.toFloat(), p)
        return ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.JPEG, 92, it) }.toByteArray()
    }

    // ------------------------------------------------------------------ les captures

    private fun capturer(scenario: ActivityScenario<MainActivity>, nom: String, attendre: Boolean = true) {
        if (attendre) {
            compose.waitForIdle()
            Thread.sleep(300)
            compose.waitForIdle()
        }
        scenario.onActivity { activite ->
            val vue = activite.window.decorView
            val image = Bitmap.createBitmap(vue.width, vue.height, Bitmap.Config.ARGB_8888)
            val toile = Canvas(image)
            vue.draw(toile)
            // Une boîte de dialogue vit dans sa propre fenêtre : on la dessine par-dessus, avec
            // l'assombrissement qu'Android pose derrière elle.
            fenetresDeDialogue(vue).forEach { dialogue ->
                toile.drawColor(0x99000000.toInt())
                // Le rendu de test pose la fenêtre en haut, sur toute la largeur ; sur un vrai
                // téléphone, elle est centrée avec des marges.
                val echelle = 0.88f
                toile.save()
                toile.translate((vue.width - dialogue.width * echelle) / 2f, (vue.height - dialogue.height * echelle) / 2f)
                toile.scale(echelle, echelle)
                dialogue.draw(toile)
                toile.restore()
            }
            // Moitié de la taille réelle : assez net pour la page, deux fois plus léger.
            val reduite = Bitmap.createScaledBitmap(image, vue.width / 2, vue.height / 2, true)
            File(sortie, "$nom.png").outputStream().use { reduite.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    /** Les autres fenêtres ouvertes par l'application (boîtes de dialogue). */
    private fun fenetresDeDialogue(principale: android.view.View): List<android.view.View> {
        val global = Class.forName("android.view.WindowManagerGlobal")
        val instance = global.getMethod("getInstance").invoke(null)
        val champ = global.getDeclaredField("mViews").apply { isAccessible = true }
        @Suppress("UNCHECKED_CAST")
        val vues = (champ.get(instance) as List<android.view.View>).toList()
        return vues.filter { it !== principale && it.width > 0 && it.visibility == android.view.View.VISIBLE }
    }

    @Test
    fun captures() {
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        lateinit var vm: NotesViewModel
        scenario.onActivity { vm = ViewModelProvider(it)[NotesViewModel::class.java] }
        val ids = remplir(vm)
        compose.waitForIdle()

        // 1. L'accueil : dossiers et notes en couleurs.
        capturer(scenario, "01-accueil")

        // 2. Une note mise en forme, en lecture.
        scenario.onActivity { vm.openFolder(ids.travail); vm.openNote(ids.reunion) }
        capturer(scenario, "02-note")

        // 3. La même en édition : le ruban façon Word.
        compose.onNodeWithContentDescription("Modifier").performClick()
        capturer(scenario, "03-edition")
        scenario.onActivity { vm.closeNote() }

        // 4. Un tableau, avec un choix de cellules à copier.
        scenario.onActivity { vm.openNote(ids.commandes) }
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Modifier").performClick()
        compose.waitForIdle()
        runCatching {
            compose.onNodeWithText("Cartouches").performTouchInput { doubleClick() }
            compose.waitForIdle()
            compose.onNodeWithText("Agrafeuse").performTouchInput { click() }
        }
        capturer(scenario, "04-tableau")
        scenario.onActivity { vm.closeNote() }

        // 5. Une image dans une note.
        scenario.onActivity { vm.openFolder(ids.voyages); vm.openNote(ids.carnet) }
        capturer(scenario, "05-image")
        scenario.onActivity { vm.closeNote(); vm.openFolder(null) }
        compose.waitForIdle()

        // 6. Les réglages : consulter ses notes depuis le navigateur d'un PC.
        scenario.onActivity { vm.showSettings = true }
        compose.waitForIdle()
        // Les réglages sont une liste paresseuse : la section n'existe qu'une fois atteinte.
        compose.onAllNodes(androidx.compose.ui.test.hasScrollAction())[0]
            .performScrollToNode(androidx.compose.ui.test.hasText("Consulter depuis un PC", substring = true))
        // La section arrive en bas de l'écran : on la remonte en haut.
        compose.onAllNodes(androidx.compose.ui.test.hasScrollAction())[0]
            .performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.ScrollBy) { it(0f, 2150f) }
        capturer(scenario, "06-reglages-pc")
        scenario.onActivity { vm.showSettings = false }
        compose.waitForIdle()

        // 7. Un dossier protégé : le mot de passe est demandé. Le curseur clignote dans le champ,
        // et l'interface n'est donc jamais « au repos » : l'horloge est avancée à la main.
        compose.mainClock.autoAdvance = false
        compose.onAllNodesWithText("Coffre")[0].performClick()
        compose.mainClock.advanceTimeBy(1_500)
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
        compose.mainClock.advanceTimeBy(500)
        capturer(scenario, "07-protection", attendre = false)
        scenario.close()
    }
}
