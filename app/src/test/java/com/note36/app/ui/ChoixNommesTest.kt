package com.note36.app.ui

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.ui.common.LockModeDialog
import com.note36.app.ui.common.SelectionDialog
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** TalkBack lit chaque choix avec son nom : « Dès que je quitte l'élément, sélectionné », pas « bouton radio ». */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ChoixNommesTest {

    private val compose = createAndroidComposeRule<ComponentActivity>()

    /** L'activité vide de l'outil d'essai n'est pas déclarée dans l'application. */
    private val activiteDeTest = object : ExternalResource() {
        override fun before() {
            val app = ApplicationProvider.getApplicationContext<Application>()
            val composant = ComponentName(app, ComponentActivity::class.java)
            val paquets = shadowOf(app.packageManager)
            paquets.addActivityIfNotPresent(composant)
            paquets.addIntentFilterForActivity(
                composant, IntentFilter(Intent.ACTION_MAIN).apply { addCategory(Intent.CATEGORY_LAUNCHER) }
            )
        }
    }

    @get:Rule
    val regles: RuleChain = RuleChain.outerRule(activiteDeTest).around(compose)

    private val sansNom = SemanticsMatcher("sans nom") { it.config.getOrNull(SemanticsProperties.Text).isNullOrEmpty() }

    @Test
    fun `le mode de reverrouillage se lit d'un bloc`() {
        var rendu: Boolean? = null
        compose.setContent { LockModeDialog("Banque", autoRelock = true, onDismiss = {}, onConfirm = { rendu = it }) }
        compose.onAllNodes(isSelectable() and sansNom).assertCountEquals(0)
        compose.onNodeWithText("Dès que je quitte l'élément").assertIsSelected()
        compose.onNodeWithText("À la fermeture de l'application").performClick().assertIsSelected()
        compose.onNodeWithText("Enregistrer").performClick()
        assertEquals(false, rendu)
    }

    @Test
    fun `une ligne a cocher dit si elle est cochee`() {
        val note = Item(type = ItemType.NOTE, title = "Courses", createdAt = 1, updatedAt = 1)
        compose.setContent { SelectionDialog("Choisir", listOf(note), "Exporter", onDismiss = {}, onConfirm = {}) }
        compose.onAllNodes(isToggleable() and sansNom).assertCountEquals(0)
        compose.onNodeWithText("Courses", substring = true).assertIsOff()
        compose.onNodeWithText("Courses", substring = true).performClick()
        compose.onNodeWithText("Courses", substring = true).assertIsOn()
    }
}
