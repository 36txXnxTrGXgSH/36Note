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
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import androidx.compose.ui.test.performClick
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
 * Images dans les cellules (1.27, D-064) dans le vrai tableau rendu par Compose : affichée sous
 * le texte, choisie d'un toucher, redimensionnée par un coin (`largeurTelephone`), supprimée par
 * sa croix. Toutes les données sont inventées (une image dessinée ici).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ImagesCelluleEditeurTest {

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

    private fun photo(): ImageRef {
        val bitmap = Bitmap.createBitmap(800, 600, Bitmap.Config.ARGB_8888).apply { eraseColor(android.graphics.Color.rgb(40, 160, 110)) }
        val octets = ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        return checkNotNull(ImageStore.enregistrerOctets(ApplicationProvider.getApplicationContext(), octets))
    }

    private fun afficher(depart: TableData): () -> TableData {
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
    fun `une image de cellule s'affiche, se choisit, se redimensionne et se supprime`() {
        val reference = photo()
        assertNotNull(ImageStore.lireChiffre(ApplicationProvider.getApplicationContext(), reference.id))
        val table = afficher(
            TableData(rows = listOf(listOf("Objet", "Photo"), listOf("Lampe", "posée"))).ajouterImage(1, 1, reference)
        )
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Image de la cellule").assertIsDisplayed()
        // Pas de coins tant qu'elle n'est pas choisie.
        compose.onAllNodesWithContentDescription("Redimensionner l'image de la cellule").assertCountEquals(0)

        compose.onNodeWithContentDescription("Image de la cellule").performClick()
        compose.waitForIdle()
        compose.onAllNodesWithContentDescription("Redimensionner l'image de la cellule").assertCountEquals(4)
        // Un appui juste après un autre dans la même cellule serait un double appui (choix de
        // cellules) : le doigt revient sur le coin un instant plus tard, comme en vrai.
        compose.mainClock.advanceTimeBy(1_000)

        // Le coin bas-droit tiré vers la gauche : une largeur choisie, plus petite qu'automatique.
        compose.onAllNodesWithContentDescription("Redimensionner l'image de la cellule")[3].performTouchInput { swipeLeft(startX = centerX, endX = centerX - 300f) }
        compose.waitForIdle()
        val largeur = table().imagesAt(1, 1).single().largeurTelephone
        assertTrue("largeurTelephone = $largeur", largeur > 0f && largeur < 1f)
        assertEquals("posée", table().rows[1][1])

        compose.onNodeWithContentDescription("Image de la cellule").assertIsDisplayed()
        compose.mainClock.advanceTimeBy(1_000)
        compose.onNodeWithContentDescription("Supprimer l'image de la cellule").performClick()
        compose.waitForIdle()
        assertTrue(table().cellImages.isEmpty())
        compose.onAllNodesWithContentDescription("Image de la cellule").assertCountEquals(0)
        // Le fichier reste jusqu'à la fermeture de la note (l'annulation peut la rendre).
        assertNotNull(ImageStore.lireChiffre(ApplicationProvider.getApplicationContext(), reference.id))
    }

    @Test
    fun `attraper un coin juste apres avoir choisi l'image n'est pas un double appui`() {
        val reference = photo()
        val table = afficher(
            TableData(rows = listOf(listOf("Objet", "Photo"), listOf("Lampe", "posée"))).ajouterImage(1, 1, reference)
        )
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Image de la cellule").performClick()
        compose.waitForIdle()
        // Le doigt revient sur un coin aussitôt (bien moins que le délai d'un double appui) : le
        // geste reste celui de l'image — pas de choix de cellules, la largeur change.
        compose.mainClock.advanceTimeBy(80)
        compose.onAllNodesWithContentDescription("Redimensionner l'image de la cellule")[3].performTouchInput { swipeLeft(startX = centerX, endX = centerX - 300f) }
        compose.waitForIdle()
        val largeur = table().imagesAt(1, 1).single().largeurTelephone
        assertTrue("largeurTelephone = $largeur", largeur > 0f && largeur < 1f)
        compose.onAllNodesWithContentDescription("Redimensionner l'image de la cellule").assertCountEquals(4)
    }
}
