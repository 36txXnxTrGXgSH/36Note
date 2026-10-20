package com.note36.app.widget

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Ce que le widget sert réellement au bureau, et ce qu'il refuse de servir.
 *
 * `NoteWidgetFactory` est le seul chemin par lequel le contenu d'une note quitte l'application
 * pour être dessiné par le **lanceur**, c'est-à-dire par un autre processus. C'est donc une
 * frontière au même titre que le pont web, et elle mérite les mêmes vérifications : un coffre
 * fermé ne doit pas laisser passer une ligne, ni même un aperçu.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class WidgetSurLeBureauTest {

    private lateinit var app: Note36App
    private val widgetId = 42

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
    }

    private fun fabrique(): NoteWidgetFactory =
        NoteWidgetFactory(app, widgetId).also { it.onDataSetChanged() }

    private fun poserNote(titre: String, vararg blocs: Block): Item {
        val maintenant = System.currentTimeMillis()
        val note = Item(
            type = ItemType.NOTE,
            title = titre,
            createdAt = maintenant,
            updatedAt = maintenant,
            blocks = blocs.toList()
        )
        app.repository.upsert(note)
        WidgetPrefs.setNoteId(app, widgetId, note.id)
        return note
    }

    // ---------------------------------------------------------------- affichage

    @Test
    fun `le widget sert les lignes de la note choisie`() {
        poserNote(
            "Courses",
            Block(id = "l", type = BlockType.BULLET, text = "pain\nlait")
        )
        val fabrique = fabrique()

        assertEquals(2, fabrique.count)
        assertTrue(fabrique.hasStableIds())
        // Deux lignes distinctes doivent avoir deux identifiants distincts, sinon la liste
        // clignote et se réordonne au moindre ajout.
        assertTrue(fabrique.getItemId(0) != fabrique.getItemId(1))
        assertNotNull(fabrique.getViewAt(0))
    }

    @Test
    fun `un widget sans note configuree ne sert rien`() {
        WidgetPrefs.oublier(app, intArrayOf(widgetId))
        assertEquals(0, fabrique().count)
    }

    @Test
    fun `une note supprimee laisse le widget vide plutot que de planter`() {
        val note = poserNote("Éphémère", Block(id = "b", text = "bonjour"))
        app.repository.delete(note.id)
        assertEquals(0, fabrique().count)
    }

    @Test
    fun `un dossier choisi par erreur ne s'affiche pas comme une note`() {
        val dossier = Item(type = ItemType.FOLDER, title = "Dossier")
        app.repository.upsert(dossier)
        WidgetPrefs.setNoteId(app, widgetId, dossier.id)
        assertEquals(0, fabrique().count)
    }

    // ---------------------------------------------------------------- notes protégées

    @Test
    fun `une note protegee et fermee ne laisse pas passer une seule ligne`() {
        val (dossier, note) = coffreVerrouille("CODE-SECRET-DU-COFFRE")
        WidgetPrefs.setNoteId(app, widgetId, note.id)

        val fabrique = fabrique()
        assertEquals(
            "Le bureau est dessiné par le lanceur : rien d'un coffre fermé ne doit y arriver",
            0,
            fabrique.count
        )
        assertNull(app.access.blocksOf(app.repository.find(note.id)!!))
        assertTrue(app.access.isLocked(app.repository.find(dossier.id)!!))
    }

    @Test
    fun `elle reapparait des qu'on l'ouvre sur le telephone, et disparait des qu'on referme`() {
        val (dossier, note) = coffreVerrouille("ligne du coffre")
        WidgetPrefs.setNoteId(app, widgetId, note.id)
        assertEquals(0, fabrique().count)

        ouvrir(dossier.id, "motdepasse36")
        assertEquals(1, fabrique().count)

        // Reverrouiller sur le téléphone doit retirer le contenu du bureau à l'instant.
        app.access.close(dossier.id)
        assertEquals(0, fabrique().count)
    }

    // ---------------------------------------------------------------- écriture depuis le bureau

    @Test
    fun `ajouter une ligne depuis le bureau se voit dans la note`() {
        val note = poserNote("Courses", Block(id = "l", type = BlockType.BULLET, text = "pain"))

        val avant = app.access.blocksOf(app.repository.find(note.id)!!)!!
        val apres = WidgetContent.append(avant, "lait") { "neuf" }
        app.access.stageBlocks(note.id, apres)
        app.access.flushPendingEncrypt()

        assertEquals(
            "pain\nlait",
            app.access.blocksOf(app.repository.find(note.id)!!)!!.first().text
        )
        assertEquals(2, fabrique().count)
    }

    @Test
    fun `ecrire dans une note protegee ouverte la reecrit chiffree`() {
        val (dossier, note) = coffreVerrouille("secret d'origine")
        ouvrir(dossier.id, "motdepasse36")

        val avant = app.access.blocksOf(app.repository.find(note.id)!!)!!
        app.access.stageBlocks(note.id, WidgetContent.replaceLine(avant, avant.first().id, 0, "corrigé du bureau"))
        app.access.flushPendingEncrypt()

        val relue = app.repository.find(note.id)!!
        assertTrue("Rien ne doit rester en clair", relue.blocks.isEmpty())
        assertNotNull(relue.encrypted)
        assertFalse(
            "Le texte écrit depuis le bureau doit être chiffré comme celui tapé dans l'application",
            relue.encrypted!!.contains("corrigé")
        )
        assertEquals("corrigé du bureau", app.access.blocksOf(relue)!!.first().text)
    }

    @Test
    fun `ecrire dans une note protegee et fermee reste sans effet`() {
        val (_, note) = coffreVerrouille("intact")
        // `stageBlocks` refuse sans clé : c'est la même garde que pour le pont web.
        val faux = listOf(Block(id = "faux", text = "écrasement"))
        assertFalse(app.access.stageBlocks(note.id, faux))
        app.access.flushPendingEncrypt()

        ouvrir(app.repository.find(note.id)!!.lockOwnerId!!, "motdepasse36")
        assertEquals("intact", app.access.blocksOf(app.repository.find(note.id)!!)!!.first().text)
    }

    // ---------------------------------------------------------------- ménage

    @Test
    fun `les widgets retires du bureau ne laissent pas d'entree derriere eux`() {
        poserNote("Note", Block(id = "b", text = "x"))
        assertNotNull(WidgetPrefs.noteId(app, widgetId))

        WidgetPrefs.oublier(app, intArrayOf(widgetId))
        assertNull(WidgetPrefs.noteId(app, widgetId))
    }

    @Test
    fun `le menage retire les entrees dont le widget n'existe plus`() {
        // Android ne prévient pas toujours d'une suppression : lanceur remplacé, restauration de
        // sauvegarde, plantage. Sans ce ménage, le fichier grossit indéfiniment.
        WidgetPrefs.setNoteId(app, 1234, "note-fantome")
        WidgetPrefs.nettoyer(app)
        assertNull(WidgetPrefs.noteId(app, 1234))
    }

    // ---------------------------------------------------------------- utilitaires

    /** Un dossier protégé contenant une note chiffrée, le tout refermé. */
    private fun coffreVerrouille(secret: String): Pair<Item, Item> {
        val (info, cle) = Crypto.createLock("motdepasse36")
        val maintenant = System.currentTimeMillis()
        val dossier = Item(
            type = ItemType.FOLDER,
            title = "Coffre",
            createdAt = maintenant,
            updatedAt = maintenant
        )
        app.repository.upsert(dossier.copy(lock = info, lockOwnerId = dossier.id))
        val note = Item(
            parentId = dossier.id,
            type = ItemType.NOTE,
            title = "Secret",
            createdAt = maintenant,
            updatedAt = maintenant,
            lockOwnerId = dossier.id,
            encrypted = app.access.encodeBlocks(cle, listOf(Block(id = "b", text = secret)))
        )
        app.repository.upsert(note)
        app.access.closeAll()
        return app.repository.find(dossier.id)!! to app.repository.find(note.id)!!
    }

    private fun ouvrir(id: String, motDePasse: String) {
        val verrou = app.repository.find(id)!!.lock!!
        val cle = Crypto.verify(verrou, motDePasse)
        assertNotNull(cle)
        app.access.open(id, cle!!)
    }
}
