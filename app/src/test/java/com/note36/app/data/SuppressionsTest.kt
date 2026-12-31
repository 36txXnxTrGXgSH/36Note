package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.exchange.MergeStrategy
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.exportedBackup
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Avis de suppression (fiche FR-075 du dépôt Windows) : chaque chemin qui retire un élément de
 * la base laisse un avis `{id, supprimeLe, origine}` dans `suppressions.json`, pour que la
 * synchronisation avec le PC propage la suppression. Notes inventées.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class SuppressionsTest {

    private lateinit var app: Note36App
    private val repo get() = app.repository
    private val mainDispatcher = StandardTestDispatcher()

    @Before
    fun setUp() {
        Dispatchers.setMain(mainDispatcher)
        app = ApplicationProvider.getApplicationContext()
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun fichier() = File(app.filesDir, Suppressions.NOM_FICHIER)

    private fun creer(titre: String, parent: String? = null, dossier: Boolean = false, expire: Long? = null): Item {
        val item = Item(
            parentId = parent,
            type = if (dossier) ItemType.FOLDER else ItemType.NOTE,
            title = titre,
            expiresAt = expire,
            createdAt = 1_000,
            updatedAt = 1_000
        )
        repo.upsert(item)
        return item
    }

    // ------------------------------------------------------------ le fichier

    @Test
    fun `avis relus par une nouvelle instance, format lisible`() {
        var maintenant = 5_000L
        val f = File(app.filesDir, "essai-suppressions.json")
        val s = Suppressions(f) { maintenant }
        s.noter(listOf("a", "b"), Suppressions.ORIGINE_TELEPHONE)
        maintenant = 6_000L
        s.noter(listOf("c"), Suppressions.ORIGINE_PONT)

        val relu = Suppressions(f) { maintenant }
        assertEquals(
            listOf(
                AvisSuppression("a", 5_000, "telephone"),
                AvisSuppression("b", 5_000, "telephone"),
                AvisSuppression("c", 6_000, "pont")
            ),
            relu.tous().sortedBy { it.id }
        )
        // Une liste JSON d'objets {id, supprimeLe, origine}, rien d'autre.
        val liste = Json.parseToJsonElement(f.readText()).jsonArray
        assertEquals(3, liste.size)
        assertEquals(setOf("id", "supprimeLe", "origine"), liste[0].jsonObject.keys)
    }

    @Test
    fun `fichier illisible, la copie de secours prend le relais`() {
        val f = File(app.filesDir, "essai-secours.json")
        val s = Suppressions(f) { 1L }
        s.noter(listOf("a"), Suppressions.ORIGINE_TELEPHONE)
        s.noter(listOf("b"), Suppressions.ORIGINE_TELEPHONE) // la copie de secours contient « a »
        f.writeText("{ illisible")
        assertEquals(listOf("a"), Suppressions(f) { 1L }.tous().map { it.id })
        // Aucun fichier temporaire ne traîne.
        assertTrue(app.filesDir.listFiles()!!.none { it.name.startsWith("suppressions") && it.name.endsWith(".tmp") })
    }

    /** FR-102 : quand le renommage échoue, l'écriture reste atomique. */
    @Test
    fun `renommage impossible, la copie de secours recoit le nouvel etat d abord`() {
        val f = File(app.filesDir, "essai-repli.json")
        val secours = File(app.filesDir, "essai-repli.json.bak")
        // Contenu de la copie de secours au moment où le repli remplace le principal (effacé).
        val vuAuRemplacement = mutableListOf<String>()
        val s = Suppressions(f, horloge = { 1L }, renommer = { _, cible ->
            if (cible == f && !f.exists() && secours.exists()) vuAuRemplacement += secours.readText()
            false
        })
        s.noter(listOf("a"), Suppressions.ORIGINE_TELEPHONE)
        s.noter(listOf("b"), Suppressions.ORIGINE_PONT)

        assertEquals(2, vuAuRemplacement.size)
        assertFalse(vuAuRemplacement[0].contains("\"b\""))
        assertTrue("La copie doit porter le nouvel état avant le principal", vuAuRemplacement[1].contains("\"b\""))
        assertEquals(listOf("a", "b"), Suppressions(f) { 1L }.tous().map { it.id })
        assertEquals(f.readText(), secours.readText())
        // Principal abîmé (écriture interrompue) : la copie porte déjà « b ».
        f.writeText("[{\"id\":\"a\",\"supp")
        assertEquals(listOf("a", "b"), Suppressions(f) { 1L }.tous().map { it.id })
        // Principal disparu entre l'effacement et la réécriture : idem.
        f.delete()
        assertEquals(listOf("a", "b"), Suppressions(f) { 1L }.tous().map { it.id })
        assertTrue(app.filesDir.listFiles()!!.none { it.name.startsWith("suppressions") && it.name.endsWith(".tmp") })
    }

    @Test
    fun `purge des avis de plus de 180 jours`() {
        val jour = 24L * 60 * 60 * 1000
        var maintenant = 1_000 * jour
        val f = File(app.filesDir, "essai-purge.json")
        val s = Suppressions(f) { maintenant }
        s.noter(listOf("vieux"), Suppressions.ORIGINE_TELEPHONE)
        maintenant += 100 * jour
        s.noter(listOf("recent"), Suppressions.ORIGINE_TELEPHONE)
        maintenant += 81 * jour // « vieux » a 181 jours, « recent » 81
        assertEquals(1, s.purger())
        assertEquals(listOf("recent"), Suppressions(f) { maintenant }.tous().map { it.id })
        assertEquals(0, s.purger())
    }

    // ------------------------------------------------------------ les chemins de suppression

    @Test
    fun `supprimer un dossier note un avis pour lui et chacun de ses descendants`() {
        val dossier = creer("Voyages", dossier = true)
        val sous = creer("Italie", parent = dossier.id, dossier = true)
        val note = creer("Billets", parent = sous.id)
        val autre = creer("À garder")

        repo.delete(dossier.id)

        val avis = repo.suppressions.tous()
        assertEquals(setOf(dossier.id, sous.id, note.id), avis.map { it.id }.toSet())
        assertTrue(avis.all { it.origine == Suppressions.ORIGINE_TELEPHONE && it.supprimeLe > 0 })
        assertNull(repo.suppressions.avisDe(autre.id))
        assertTrue("écrit aussitôt sur le disque", fichier().readText().contains(note.id))
    }

    @Test
    fun `supprimer depuis l ecran passe par le meme chemin`() {
        val viewModel = NotesViewModel(app)
        val note = viewModel.createNote(null, "Liste de courses")!!
        viewModel.delete(note)
        assertEquals(Suppressions.ORIGINE_TELEPHONE, repo.suppressions.avisDe(note)?.origine)
    }

    @Test
    fun `une suppression recue de la synchronisation garde son origine`() {
        val note = creer("Venue du PC")
        repo.delete(note.id, Suppressions.ORIGINE_SYNCHRO)
        assertEquals(Suppressions.ORIGINE_SYNCHRO, repo.suppressions.avisDe(note.id)?.origine)
    }

    @Test
    fun `une note temporaire expiree laisse un avis d expiration`() {
        val dossier = creer("Temporaire", dossier = true, expire = 1)
        val dedans = creer("Dedans", parent = dossier.id)
        val permanente = creer("Permanente")
        assertEquals(1, repo.purgeExpired())
        assertEquals(
            mapOf(dossier.id to "expiration", dedans.id to "expiration"),
            repo.suppressions.tous().associate { it.id to it.origine }
        )
        assertNull(repo.suppressions.avisDe(permanente.id))
    }

    @Test
    fun `tout supprimer note un avis par element et garde le fichier des avis`() = runTest {
        val viewModel = NotesViewModel(app)
        viewModel.computeDispatcher = mainDispatcher
        val dossier = viewModel.createFolder(null, "Archives")!!
        val note = viewModel.createNote(dossier, "Vieille note")!!
        val racine = viewModel.createNote(null, "Idée")!!
        repo.flush()
        advanceUntilIdle()

        viewModel.deleteEverything()
        advanceUntilIdle()
        Thread.sleep(300) // l'effacement des fichiers part sur le fil d'entrée-sortie

        assertTrue(repo.items.value.isEmpty())
        assertEquals(setOf(dossier, note, racine), repo.suppressions.tous().map { it.id }.toSet())
        assertTrue(fichier().exists())
        assertFalse("36note.json effacé", File(app.filesDir, "36note.json").exists())
        assertEquals(3, Suppressions(fichier()).tous().size)
    }

    @Test
    fun `un element qui revient n est plus supprime`() {
        val note = creer("Recette")
        repo.delete(note.id)
        assertEquals(note.id, repo.suppressions.avisDe(note.id)?.id)
        repo.upsert(note)
        assertNull(repo.suppressions.avisDe(note.id))
        assertTrue(repo.suppressions.estVide())
    }

    /**
     * L'import d'un `.36note` donne toujours de **nouveaux** identifiants (`DocumentMerge`) : les
     * éléments réimportés sont des éléments neufs, et les avis des anciens identifiants restent
     * valables (le PC doit supprimer les anciens et recevoir les nouveaux).
     */
    @Test
    fun `reimporter une sauvegarde apres suppression fonctionne`() = runTest {
        val viewModel = NotesViewModel(app)
        viewModel.computeDispatcher = mainDispatcher
        val dossier = viewModel.createFolder(null, "Travail")!!
        val note = viewModel.createNote(dossier, "Réunion")!!
        val sauvegarde = viewModel.exportedBackup()
        // L'export ne transporte aucun avis.
        assertFalse(sauvegarde.contains("supprimeLe"))

        viewModel.delete(dossier)
        assertEquals(setOf(dossier, note), repo.suppressions.tous().map { it.id }.toSet())

        val ajoutes = viewModel.importContent(sauvegarde)
        if (viewModel.pendingImport != null) viewModel.confirmPendingImport(MergeStrategy.NEWEST)
        advanceUntilIdle()

        assertEquals(2, ajoutes)
        assertEquals(listOf("Réunion", "Travail"), repo.items.value.map { it.title }.sorted())
        // Ils reviennent sous leur identifiant : le PC les reconnaît, et ils ne sont plus supprimés.
        assertEquals(setOf(dossier, note), repo.items.value.map { it.id }.toSet())
        assertTrue(repo.suppressions.tous().isEmpty())
    }

    @Test
    fun `36note json garde son format, sans aucun avis`() {
        val note = creer("Éphémère")
        creer("Reste")
        repo.delete(note.id)
        repo.flush()
        Thread.sleep(300)
        val texte = File(app.filesDir, "36note.json").readText()
        assertFalse(texte.contains("supprimeLe"))
        assertFalse(texte.contains(note.id))
        // Une version antérieure le relit comme avant : mêmes clés de document.
        assertEquals(
            setOf("app", "version", "exportedAt", "items", "images"),
            Json.parseToJsonElement(texte).jsonObject.keys
        )
    }

    @Test
    fun `au demarrage, purge et avis d elements encore presents retires`() {
        val present = creer("Toujours là")
        repo.flush()
        Thread.sleep(300)
        val jour = 24L * 60 * 60 * 1000
        val maintenant = System.currentTimeMillis()
        Suppressions(fichier()) { maintenant - 200 * jour }.noter(listOf("tres-vieux"), "telephone")
        Suppressions(fichier()) { maintenant }.noter(listOf(present.id, "parti"), "telephone")

        val relu = NotesRepository(app)

        assertEquals(listOf("parti"), relu.suppressions.tous().map { it.id })
    }
}
