package com.note36.app.ui.editor

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.test.core.app.ApplicationProvider
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.robolectric.Shadows.shadowOf
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.click
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import com.note36.app.data.TableData
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Les « + » d'insertion du tableau, dans le vrai composant rendu par Compose.
 *
 * On touche les zones comme le ferait un doigt, et on vérifie où la ligne ou la colonne est
 * arrivée. Une capture du rendu est aussi écrite dans `build/`, pour voir les « + » à l'œil.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TableauPlusTest {

    private val compose = createAndroidComposeRule<ComponentActivity>()

    /**
     * Le composant est affiché dans une `ComponentActivity` vide, que l'application ne déclare
     * pas (et ne doit pas déclarer : elle finirait dans l'APK). On la présente au gestionnaire
     * de paquets simulé avant que la règle Compose ne la lance.
     */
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

    private val depart = TableData(
        rows = listOf(listOf("Nom", "Âge"), listOf("Alice", "30"), listOf("Bob", "25"))
    )

    private fun afficher(): () -> TableData {
        var courant = depart
        compose.setContent {
            var table by remember { mutableStateOf(depart) }
            MaterialTheme {
                Surface(Modifier.padding(16.dp)) {
                    TableBlockEditor(
                        table = table,
                        editing = true,
                        accent = Color(0xFF26A69A),
                        onChange = {
                            table = it
                            courant = it
                        }
                    )
                }
            }
        }
        return { courant }
    }

    @Test
    fun `le plus entre deux lignes insere une ligne entre elles`() {
        val table = afficher()
        compose.onNodeWithContentDescription("Insérer une ligne après la ligne 2").performClick()
        assertEquals(listOf("Nom", "Alice", "", "Bob"), table().rows.map { it[0] })

        // La zone du dessous de la séparation (haut de la ligne suivante) insère au même endroit.
        compose.onNodeWithContentDescription("Insérer une ligne avant la ligne 4").performClick()
        assertEquals(listOf("Nom", "Alice", "", "", "Bob"), table().rows.map { it[0] })
    }

    @Test
    fun `le plus entre deux colonnes insere une colonne entre elles`() {
        val table = afficher()
        compose.onNodeWithContentDescription("Insérer une colonne après la colonne 1").performClick()
        assertEquals(listOf("Nom", "", "Âge"), table().rows[0])
    }

    @Test
    fun `on n'insere pas au-dessus de la ligne de titres`() {
        val table = afficher()
        compose.onNodeWithContentDescription("Insérer une ligne avant la ligne 1").performClick()
        assertEquals(3, table().rowCount)
    }

    @Test
    fun `une ligne ajoutee se choisit par double appui comme les autres`() {
        afficher()
        compose.onNodeWithText("Alice").performTouchInput { click() } // le tableau est touché une première fois
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Insérer une ligne avant la ligne 3").performClick()
        compose.onNodeWithContentDescription("Insérer une ligne avant la ligne 3").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Bob").performTouchInput { doubleClick() } // désormais ligne 5
        compose.waitForIdle()
        compose.onNodeWithText("Copier").assertExists()
    }

    @Test
    fun `capture du tableau en edition`() {
        afficher()
        compose.waitForIdle()
        // `captureToImage` attend un rafraîchissement que Robolectric ne produit pas : on dessine
        // directement la vue racine dans une image.
        val vue = compose.activity.window.decorView
        val image = Bitmap.createBitmap(vue.width, 900, Bitmap.Config.ARGB_8888)
        vue.draw(android.graphics.Canvas(image))
        val sortie = File("build/captures/tableau-plus.png").apply { parentFile?.mkdirs() }
        sortie.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
