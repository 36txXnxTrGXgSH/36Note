package com.note36.app.ui

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.MergeStrategy
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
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
 * Import d'une sauvegarde `.36note` et coffres existants (fiche FR-104, décision D-028) : rien
 * n'entre en clair dans un dossier protégé. Coffre ouvert, le contenu importé y est chiffré ;
 * coffre fermé, tout l'import est refusé et l'utilisateur est invité à l'ouvrir d'abord.
 * Toutes les données sont inventées.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ImportCoffresTest {

    private lateinit var viewModel: NotesViewModel
    private val mainDispatcher = StandardTestDispatcher()
    private lateinit var coffreId: String
    private lateinit var secreteId: String

    @Before
    fun setUp() {
        Dispatchers.setMain(mainDispatcher)
        viewModel = NotesViewModel(ApplicationProvider.getApplicationContext<Note36App>())
        viewModel.computeDispatcher = mainDispatcher
        coffreId = viewModel.createFolder(null, "Coffre")!!
        assertTrue(viewModel.poserMotDePasse(coffreId, "motdepasse36"))
        secreteId = viewModel.createNote(coffreId, "Secret")!!
        viewModel.updateBlocks(secreteId, listOf(Block(id = "b1", type = BlockType.TEXT, text = "contenu d'origine")))
        viewModel.closeNote()
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun coffre() = viewModel.find(coffreId)!!

    private fun texte(item: Item) = viewModel.blocksOf(item)?.joinToString("|") { it.text }

    /**
     * Ancienne sauvegarde du même coffre (même chemin, même verrou) contenant une note en clair :
     * exactement ce qui faisait entrer du texte en clair dans le coffre avant D-028.
     */
    private fun sauvegarde(vararg notes: Item): String = Exporter.toNote36(listOf(coffre()) + notes)

    private fun noteEnClair(titre: String, texte: String, protegee: Boolean = false) = Item(
        id = "note-$titre", parentId = coffreId, type = ItemType.NOTE, title = titre,
        createdAt = 1, updatedAt = System.currentTimeMillis() + 60_000,
        lockOwnerId = coffreId.takeIf { protegee },
        blocks = listOf(Block(id = "b-$titre", type = BlockType.TEXT, text = texte)),
    )

    @Test
    fun `note en clair d une ancienne sauvegarde, coffre ouvert, chiffree a l arrivee`() = runTest {
        val compte = viewModel.importContent(sauvegarde(noteEnClair("Ajout", "texte ajouté")), targetFolderId = null)
        assertEquals(1, compte)

        val ajout = viewModel.items.value.single { it.title == "Ajout" }
        assertEquals(coffreId, ajout.parentId)
        assertEquals(coffreId, ajout.lockOwnerId)
        assertTrue("Aucun texte en clair dans le fichier", ajout.blocks.isEmpty())
        assertNotNull(ajout.encrypted)
        assertEquals("texte ajouté", texte(ajout))
    }

    @Test
    fun `note en clair d une ancienne sauvegarde, coffre ferme, import refuse en entier`() = runTest {
        viewModel.relock(coffreId)
        val avant = viewModel.items.value

        val compte = viewModel.importContent(
            sauvegarde(noteEnClair("Ajout", "texte ajouté"), noteEnClair("Autre", "autre texte")),
            targetFolderId = null,
        )

        assertEquals(IMPORT_REFUSE, compte)
        assertEquals("Rien n'est écrit", avant, viewModel.items.value)
        assertTrue(viewModel.importMessage.orEmpty(), viewModel.importMessage.orEmpty().startsWith("Ouvrez d'abord le dossier protégé"))
        assertTrue(viewModel.importMessage.orEmpty().contains("Coffre"))
    }

    @Test
    fun `note remplacee dans un coffre ouvert, la nouvelle version y est chiffree`() = runTest {
        val remplacement = noteEnClair("Secret", "contenu remplacé", protegee = true)
        assertEquals(PENDING_IMPORT, viewModel.importContent(sauvegarde(remplacement), targetFolderId = null))
        viewModel.confirmPendingImport(MergeStrategy.REPLACE)
        advanceUntilIdle()

        val secrete = viewModel.find(secreteId)!!
        assertTrue(secrete.blocks.isEmpty())
        assertNotNull(secrete.encrypted)
        assertEquals(coffreId, secrete.lockOwnerId)
        assertEquals("contenu remplacé", texte(secrete))
        assertEquals(1, viewModel.items.value.count { it.title.startsWith("Secret") })
    }

    @Test
    fun `note remplacee dans un coffre ferme, rien n est ecrit`() = runTest {
        viewModel.relock(coffreId)
        val avant = viewModel.find(secreteId)!!
        val remplacement = noteEnClair("Secret", "contenu remplacé", protegee = true)
        assertEquals(PENDING_IMPORT, viewModel.importContent(sauvegarde(remplacement), targetFolderId = null))
        viewModel.confirmPendingImport(MergeStrategy.REPLACE)
        advanceUntilIdle()

        assertEquals(avant, viewModel.find(secreteId))
        assertTrue(viewModel.importMessage.orEmpty().startsWith("Ouvrez d'abord le dossier protégé"))
        assertTrue(viewModel.ouvrirCoffre(coffreId, "motdepasse36"))
        assertEquals("contenu d'origine", texte(viewModel.find(secreteId)!!))
    }

    @Test
    fun `une sauvegarde sans le verrou ne retire pas la protection du coffre`() = runTest {
        val sansVerrou = coffre().copy(lock = null, lockOwnerId = null)
        val enClair = noteEnClair("Secret", "version sans protection")
        val compte = viewModel.importContent(Exporter.toNote36(listOf(sansVerrou, enClair)), targetFolderId = null)
        if (compte == PENDING_IMPORT) {
            viewModel.confirmPendingImport(MergeStrategy.REPLACE)
            advanceUntilIdle()
        }

        // Le coffre garde son verrou et sa note chiffrée ; la version sans protection arrive à côté.
        assertEquals(coffreId, coffre().lockOwnerId)
        assertNotNull(coffre().lock)
        val secrete = viewModel.find(secreteId)!!
        assertNotNull(secrete.encrypted)
        assertEquals("contenu d'origine", texte(secrete))
        val copie = viewModel.items.value.single { it.isFolder && it.id != coffreId }
        assertTrue(copie.title.endsWith("(importé)"))
        assertFalse(copie.isProtected)
    }
}
