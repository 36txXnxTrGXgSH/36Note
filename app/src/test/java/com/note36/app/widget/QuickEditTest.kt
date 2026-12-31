package com.note36.app.widget

import android.content.Intent
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** La fenêtre du widget : tout ce qui est tapé est enregistré, et ce qui ne l'est pas se dit. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class QuickEditTest {

    @get:Rule
    val compose = createEmptyComposeRule()

    private val app: Note36App = ApplicationProvider.getApplicationContext()
    private val note = Item(
        type = ItemType.NOTE, title = "Courses", createdAt = 1, updatedAt = 1,
        blocks = listOf(Block(id = "liste", type = BlockType.BULLET, text = "pain\nlait"))
    )

    private fun ouvrir(ajout: Boolean = false): ActivityScenario<QuickEditActivity> {
        app.repository.upsert(note)
        return ActivityScenario.launch(Intent(app, QuickEditActivity::class.java).apply {
            putExtra(NoteWidgetProvider.EXTRA_NOTE, note.id)
            if (ajout) putExtra(NoteWidgetProvider.EXTRA_AJOUT, true)
            else putExtra(NoteWidgetProvider.EXTRA_BLOC, "liste").putExtra(NoteWidgetProvider.EXTRA_RANG, 1)
        })
    }

    private fun texte() = app.repository.find(note.id)!!.blocks.first().text

    @Test
    fun `fermer aussitot apres avoir tape garde les dernieres lettres`() {
        ouvrir().use {
            compose.mainClock.autoAdvance = false
            compose.mainClock.advanceTimeBy(200)
            compose.onNode(hasSetTextAction()).performTextReplacement("lait frais")
            compose.mainClock.advanceTimeBy(50)
            compose.onNodeWithText("Fermer").performClick()
            compose.mainClock.advanceTimeBy(50)
        }
        assertEquals("pain\nlait frais", texte())
    }

    @Test
    fun `tourner le telephone garde ce qui est tape`() {
        ouvrir(ajout = true).use { ecran ->
            compose.onNode(hasSetTextAction()).performTextInput("beurre")
            ecran.recreate()
            compose.onNode(hasSetTextAction() and hasText("beurre")).assertExists()
        }
    }

    @Test
    fun `revenir au texte de depart est enregistre aussi`() {
        ouvrir().use {
            compose.onNode(hasSetTextAction()).performTextReplacement("lait frais")
            compose.mainClock.advanceTimeBy(1000)
            compose.waitForIdle()
            compose.onNode(hasSetTextAction()).performTextReplacement("lait")
            compose.mainClock.advanceTimeBy(1000)
            compose.waitForIdle()
        }
        assertEquals("pain\nlait", texte())
    }

    @Test
    fun `note supprimee entre-temps, la fenetre ne dit pas enregistre`() {
        ouvrir().use {
            app.repository.delete(note.id)
            compose.onNode(hasSetTextAction()).performTextReplacement("lait frais")
            compose.mainClock.advanceTimeBy(1000)
            compose.waitForIdle()
            compose.onNodeWithText("Enregistré", substring = true).assertDoesNotExist()
            compose.onNodeWithText("Non enregistré", substring = true).assertExists()
        }
    }
}
