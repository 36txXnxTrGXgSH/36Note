package com.note36.app.ui

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.exchange.ImportRouter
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
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Déroule le parcours réel de l'application : créer des notes, exporter la sauvegarde,
 * puis la réimporter. C'est le chemin exact suivi sur le téléphone, ViewModel et stockage compris.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ImportFlowTest {

    private lateinit var viewModel: NotesViewModel
    private val mainDispatcher = StandardTestDispatcher()

    @Before
    fun setUp() {
        // viewModelScope s'exécute sur le fil principal : on le remplace pour les tests
        Dispatchers.setMain(mainDispatcher)
        val application = ApplicationProvider.getApplicationContext<Note36App>()
        viewModel = NotesViewModel(application)
        // Traitements lourds sur le même ordonnanceur virtuel : les tests sont déterministes
        viewModel.computeDispatcher = mainDispatcher
        // Base d'essai : un dossier avec deux notes, plus une note à la racine
        val folder = viewModel.createFolder(null, "Travail")!!
        viewModel.createNote(folder, "Réunion")
        viewModel.createNote(folder, "Budget")
        viewModel.createNote(null, "Idées")
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun titles() = viewModel.items.value.map { it.title }.sorted()

    @Test
    fun `reimporter la sauvegarde complete ne duplique rien`() = runTest {
        val before = titles()
        val backup = viewModel.exportedBackup()

        val result = viewModel.importContent(backup)

        // Tout existe déjà : l'application doit demander quoi faire, sans rien créer
        assertEquals(PENDING_IMPORT, result)
        assertNotNull(viewModel.pendingImport)
        assertEquals(before, titles())

        viewModel.confirmPendingImport(MergeStrategy.NEWEST)
        advanceUntilIdle()

        assertEquals(before, titles())
        assertNull(viewModel.pendingImport)
    }

    @Test
    fun `garder mes notes actuelles ne cree pas de doublons`() = runTest {
        val before = titles()
        val backup = viewModel.exportedBackup()

        viewModel.importContent(backup)
        viewModel.confirmPendingImport(MergeStrategy.KEEP_MINE)
        advanceUntilIdle()

        assertEquals(before, titles())
    }

    @Test
    fun `remplacer par le fichier ne cree pas de doublons`() = runTest {
        val before = titles()
        val backup = viewModel.exportedBackup()

        viewModel.importContent(backup)
        viewModel.confirmPendingImport(MergeStrategy.REPLACE)
        advanceUntilIdle()

        assertEquals(before, titles())
    }

    @Test
    fun `trois imports successifs laissent la base inchangee`() = runTest {
        val before = titles()
        val backup = viewModel.exportedBackup()

        repeat(3) {
            viewModel.importContent(backup)
            viewModel.confirmPendingImport(MergeStrategy.NEWEST)
            advanceUntilIdle()
            assertEquals("Doublons au tour $it : " + titles(), before, titles())
        }
    }

    @Test
    fun `une note absente de l appareil est bien ajoutee`() = runTest {
        val backup = viewModel.exportedBackup()
        // On supprime une note : la sauvegarde doit la restituer
        val removed = viewModel.items.value.first { it.title == "Idées" }
        viewModel.delete(removed.id)
        assertTrue("Idées" !in titles())

        viewModel.importContent(backup)
        if (viewModel.pendingImport != null) {
            viewModel.confirmPendingImport(MergeStrategy.NEWEST)
            advanceUntilIdle()
        }

        assertTrue("Idées" in titles())
        assertEquals(4, viewModel.items.value.size)
    }

    @Test
    fun `importer une sauvegarde depuis un dossier ne duplique pas`() = runTest {
        val before = titles()
        val backup = viewModel.exportedBackup()

        // L'utilisateur est entré dans un dossier avant de lancer l'import
        val folder = viewModel.items.value.first { it.isFolder }
        viewModel.openFolder(folder.id)

        viewModel.importContent(backup)
        if (viewModel.pendingImport != null) {
            viewModel.confirmPendingImport(MergeStrategy.NEWEST)
            advanceUntilIdle()
        }

        assertEquals("Doublons créés : " + titles(), before, titles())
    }

    @Test
    fun `une note partagee seule rejoint le dossier ouvert`() = runTest {
        val folder = viewModel.items.value.first { it.isFolder }
        val note = viewModel.items.value.first { it.title == "Réunion" }

        // Fichier .36note d'une seule note, comme le produit le partage
        val shared = viewModel.exportedDocument(note)
        viewModel.openFolder(folder.id)

        viewModel.importContent(shared)
        if (viewModel.pendingImport != null) {
            viewModel.confirmPendingImport(MergeStrategy.NEWEST)
            advanceUntilIdle()
        }

        // Elle retrouve sa place dans le dossier, sans copie à la racine
        assertEquals(1, viewModel.items.value.count { it.title == "Réunion" })
        assertEquals(folder.id, viewModel.items.value.first { it.title == "Réunion" }.parentId)
    }

    @Test
    fun `import depuis les reglages avec selection ne duplique pas`() = runTest {
        val before = titles()
        val backup = viewModel.exportedBackup()

        // Parcours de l'écran Réglages : aperçu, sélection de tout, puis import
        val candidates = ImportRouter.routeText(backup) as ImportRouter.Outcome.Document
        assertEquals(4, candidates.items.size)

        val result = viewModel.importParsed(candidates, candidates.items.map { it.id }.toSet())
        assertEquals(PENDING_IMPORT, result)

        viewModel.confirmPendingImport(MergeStrategy.NEWEST)
        advanceUntilIdle()

        assertEquals(before, titles())
    }
}
