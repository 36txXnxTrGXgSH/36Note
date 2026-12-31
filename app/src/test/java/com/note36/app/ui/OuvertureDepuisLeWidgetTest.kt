package com.note36.app.ui

import android.content.Intent
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import com.note36.app.BuildConfig
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.widget.NoteWidgetProvider
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Une note touchée sur le bureau s'affiche, où que 36Note soit resté. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class OuvertureDepuisLeWidgetTest {

    @get:Rule
    val compose = createEmptyComposeRule()

    private val app: Note36App = ApplicationProvider.getApplicationContext()

    @Test
    fun `depuis les Reglages, la note demandee remplace l'ecran`() {
        app.settings.setDerniereVersionVue(BuildConfig.VERSION_CODE)
        val note = Item(type = ItemType.NOTE, title = "Courses du samedi", createdAt = 1, updatedAt = 1)

        // Sans `use` : l'écran change son intention, et l'outil d'essai attendrait sa fermeture sans fin.
        val ecran = ActivityScenario.launch(MainActivity::class.java)
        ecran.onActivity {
            val modele = ViewModelProvider(it)[NotesViewModel::class.java]
            // Le modèle retient la première application créée dans la machine Java : pas toujours [app].
            modele.getApplication<Note36App>().repository.upsert(note)
            modele.showSettings = true
        }
        compose.waitForIdle()
        compose.onNodeWithText("Système").assertExists()

        ecran.onActivity {
            it.recevoir(Intent(app, MainActivity::class.java).apply {
                action = MainActivity.ACTION_OUVRIR_NOTE
                putExtra(NoteWidgetProvider.EXTRA_NOTE, note.id)
            })
        }
        compose.waitForIdle()
        compose.onNodeWithText("Système").assertDoesNotExist()
        compose.onAllNodesWithText("Courses du samedi")[0].assertExists()
    }

    /** `onNewIntent` est protégé : c'est ce qu'appelle Android quand l'application est déjà ouverte. */
    private fun MainActivity.recevoir(intention: Intent) =
        android.app.Activity::class.java.getDeclaredMethod("onNewIntent", Intent::class.java)
            .apply { isAccessible = true }.invoke(this, intention)
}
