package com.note36.app.ui.editor

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import androidx.activity.ComponentActivity
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.common.ColorPickerDialog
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
 * Une note ouverte à l'écran et modifiée ailleurs au même moment (partage, page web, PC, widget) :
 * ni la frappe suivante ni « Annuler » ne doivent effacer ce qui vient d'arriver.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class NoteChangeeAilleursTest {

    private val compose = createAndroidComposeRule<ComponentActivity>()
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

    private val app: Note36App = ApplicationProvider.getApplicationContext()
    private lateinit var note: String

    private fun bloc(texte: String) = Block(type = BlockType.TEXT, text = texte)

    private fun ouvrir() {
        val viewModel = NotesViewModel(app)
        note = viewModel.createNote(null, "Courses")!!
        viewModel.updateBlocks(note, listOf(bloc("pain")))
        compose.setContent { MaterialTheme { NoteEditorScreen(viewModel, note, null) } }
    }

    private fun textes() = app.access.blocksOf(app.repository.find(note)!!)!!.map { it.text }

    private fun ajoutDuPc() {
        app.access.stageBlocks(note, app.access.blocksOf(app.repository.find(note)!!)!! + bloc("lait du PC"))
        compose.waitForIdle()
    }

    private fun champ(texte: String) = compose.onNode(hasText(texte, substring = true) and hasSetTextAction())

    private fun modifier() {
        compose.onNode(hasText("pain", substring = true)).performClick()
        compose.mainClock.advanceTimeBy(500)
        compose.waitForIdle()
    }

    @Test
    fun `en modification, la frappe suivante garde ce qui est arrive d'ailleurs`() {
        ouvrir()
        modifier()
        champ("pain").performTextInput("s")
        compose.waitForIdle()
        ajoutDuPc()

        champ("pain").performTextInput("t")
        compose.waitForIdle()

        assertEquals(2, textes().size)
        assertEquals("lait du PC", textes().last())
        assertTrue(textes().first(), "s" in textes().first() && "t" in textes().first())
    }

    @Test
    fun `annuler ne remonte pas avant l'arrivee d'un autre contenu`() {
        ouvrir()
        ajoutDuPc()
        app.repository.updateItem(note) { it.copy(title = "Courses du samedi") }
        compose.waitForIdle()
        modifier()
        champ("pain").performTextInput("s")
        compose.waitForIdle()

        repeat(2) {
            runCatching { compose.onNodeWithContentDescription("Annuler").performClick() }
            compose.waitForIdle()
        }

        assertEquals(listOf("pain", "lait du PC"), textes())
        assertEquals("Courses du samedi", app.repository.find(note)!!.title)
    }

    @Test
    fun `les couleurs ont un nom pour qui ne voit pas l'ecran`() {
        compose.setContent { MaterialTheme { ColorPickerDialog(current = 5, onDismiss = {}, onPick = {}) } }
        compose.onNodeWithContentDescription("Bleu").assertIsSelected()
    }
}
