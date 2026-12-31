package com.note36.app.ui

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Écriture des notes protégées.
 *
 * Le chiffrement est regroupé entre deux frappes : ces tests vérifient que rien ne se perd
 * aux points de sortie (fermeture, reverrouillage) et qu'une note verrouillée reste intacte.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ProtectedEditingTest {

    private lateinit var viewModel: NotesViewModel
    private val mainDispatcher = StandardTestDispatcher()

    private lateinit var folderId: String
    private lateinit var noteId: String

    private val password = "motdepasse36"
    private val secret = "contenu confidentiel"

    @Before
    fun setUp() {
        Dispatchers.setMain(mainDispatcher)
        viewModel = NotesViewModel(ApplicationProvider.getApplicationContext<Note36App>())
        viewModel.computeDispatcher = mainDispatcher

        folderId = viewModel.createFolder(null, "Coffre")!!
        assertTrue(viewModel.poserMotDePasse(folderId, password))
        noteId = viewModel.createNote(folderId, "Secret")!!
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun write(text: String) {
        viewModel.updateBlocks(noteId, listOf(Block(id = "bloc", type = BlockType.TEXT, text = text)))
    }

    private fun storedText(): String? =
        viewModel.find(noteId)?.let { viewModel.blocksOf(it) }?.firstOrNull()?.text

    @Test
    fun `fermer la note chiffre ce qui restait a ecrire`() = runTest {
        write(secret)
        viewModel.closeNote()

        val stored = viewModel.find(noteId)!!
        assertTrue("Le contenu en clair ne doit pas rester dans le fichier", stored.blocks.isEmpty())
        assertNotNull(stored.encrypted)
        assertFalse(stored.encrypted!!.contains("confidentiel"))
    }

    @Test
    fun `reverrouiller puis rouvrir restitue la derniere frappe`() = runTest {
        write(secret)
        // Le reverrouillage efface la clé : ce qui restait à chiffrer doit l'être avant.
        viewModel.relockAll()

        assertTrue(viewModel.ouvrirCoffre(folderId, password))
        assertEquals(secret, storedText())
    }

    @Test
    fun `une note verrouillee ne peut pas etre ecrasee`() = runTest {
        write(secret)
        viewModel.relockAll()

        // Sans la clé, l'écriture doit être sans effet — et ne pas polluer le cache en clair.
        write("écrasement")

        assertTrue(viewModel.ouvrirCoffre(folderId, password))
        assertEquals(secret, storedText())
    }

    @Test
    fun `retirer la protection conserve la derniere frappe`() = runTest {
        write(secret)
        assertTrue(viewModel.removeLock(folderId))

        val stored = viewModel.find(noteId)!!
        assertEquals(secret, stored.blocks.firstOrNull()?.text)
        assertTrue(stored.encrypted == null)
    }
}
