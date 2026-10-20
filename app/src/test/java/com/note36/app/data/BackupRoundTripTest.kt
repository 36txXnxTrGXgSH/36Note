package com.note36.app.data

import com.note36.app.data.exchange.DocumentMerge
import com.note36.app.data.exchange.Exporter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Reproduit le parcours réel d'une sauvegarde : exporter toute la base, puis réimporter
 * le fichier sur le même téléphone. Rien ne doit être dupliqué.
 */
class BackupRoundTripTest {

    private var counter = 0
    private val nextId: () -> String = { "new-${counter++}" }

    /** Base d'exemple : un dossier ordinaire et un dossier protégé par mot de passe. */
    private fun sampleBase(): List<Item> {
        val lock = LockInfo(salt = "c2VsMTIz", check = "Y2hlY2s=")
        return listOf(
            Item(id = "f1", type = ItemType.FOLDER, title = "Travail", updatedAt = 1_000),
            Item(
                id = "n1", parentId = "f1", type = ItemType.NOTE, title = "Réunion",
                updatedAt = 2_000, blocks = listOf(Block(id = "b1", text = "ordre du jour"))
            ),
            Item(
                id = "f2", type = ItemType.FOLDER, title = "Privé",
                updatedAt = 3_000, lock = lock, lockOwnerId = "f2"
            ),
            // Note protégée par le dossier : elle n'a pas de verrou propre
            Item(
                id = "n2", parentId = "f2", type = ItemType.NOTE, title = "Codes",
                updatedAt = 4_000, encrypted = "Y2hpZmZyZQ==", lockOwnerId = "f2"
            ),
            Item(id = "n3", type = ItemType.NOTE, title = "Idées", updatedAt = 5_000)
        )
    }

    private fun reimport(base: List<Item>): DocumentMerge.Result {
        val file = Exporter.toNote36(base)
        val parsed = Exporter.parseNote36(file, targetParentId = null)
        return DocumentMerge.merge(parsed, existing = base, destination = null, newId = nextId)
    }

    @Test
    fun `reimporter sa propre sauvegarde ne cree aucun doublon`() {
        val base = sampleBase()
        val result = reimport(base)

        assertTrue(
            "Éléments dupliqués : " + result.inserted.joinToString { it.title },
            result.inserted.isEmpty()
        )
        assertTrue(result.replaced.isEmpty())
    }

    @Test
    fun `une note protegee par son dossier n est pas dupliquee`() {
        val base = sampleBase()
        val result = reimport(base)
        assertTrue(result.inserted.none { it.title.startsWith("Codes") })
    }

    @Test
    fun `deux imports successifs restent stables`() {
        val base = sampleBase()
        val first = reimport(base)
        assertTrue(first.inserted.isEmpty())

        val second = reimport(base)
        assertTrue(second.inserted.isEmpty())
    }

    @Test
    fun `importer dans un dossier protege ne duplique pas a chaque fois`() {
        val lock = LockInfo(salt = "c2VsMTIz", check = "Y2hlY2s=")
        val destination = Item(id = "coffre", type = ItemType.FOLDER, title = "Coffre", lock = lock, lockOwnerId = "coffre")
        // Note déjà adoptée par le dossier protégé (chiffrée avec sa clé)
        val adopted = Item(
            id = "n1", parentId = "coffre", type = ItemType.NOTE, title = "Courses",
            updatedAt = 1_000, encrypted = "Y2hpZmZyZQ==", lockOwnerId = "coffre"
        )
        var base = listOf(destination, adopted)

        // Le fichier importé contient la même note, en clair (exportée avant protection)
        val file = listOf(Item(id = "N", type = ItemType.NOTE, title = "Courses", updatedAt = 1_000))

        repeat(3) {
            val parsed = Exporter.parseNote36(Exporter.toNote36(file), targetParentId = "coffre")
            val result = DocumentMerge.merge(
                imported = parsed,
                existing = base,
                destination = "coffre",
                destinationOwner = "coffre",
                newId = nextId
            )
            assertTrue(
                "Doublon créé au tour $it : " + result.inserted.joinToString { item -> item.title },
                result.inserted.isEmpty()
            )
            base = base.map { item -> result.replaced[item.id] ?: item } + result.inserted
        }

        assertEquals(2, base.size)
    }

    @Test
    fun `une echeance deja passee n est pas reprise du fichier`() {
        val expired = System.currentTimeMillis() - 60_000
        val base = listOf(Item(id = "n1", type = ItemType.NOTE, title = "Projet", updatedAt = 1_000))
        val file = listOf(
            Item(id = "N", type = ItemType.NOTE, title = "Projet", updatedAt = 9_000, expiresAt = expired)
        )

        val result = DocumentMerge.merge(file, base, newId = nextId)

        // Sans cette précaution, la note locale serait effacée dans la minute
        assertEquals(null, result.replaced["n1"]!!.expiresAt)
    }

    @Test
    fun `rejoindre un dossier existant n est pas un conflit`() {
        val base = listOf(Item(id = "f1", type = ItemType.FOLDER, title = "Archives", updatedAt = 1_000))
        val file = listOf(
            Item(id = "F", type = ItemType.FOLDER, title = "Archives", updatedAt = 1_000),
            Item(id = "N", parentId = "F", type = ItemType.NOTE, title = "Tout neuf", updatedAt = 2_000)
        )

        val result = DocumentMerge.merge(file, base, newId = nextId)

        assertEquals(1, result.inserted.size)
        // Aucune question à poser : rien n'est écrasé
        assertEquals(0, result.conflicts)
    }

    @Test
    fun `une sauvegarde plus recente met a jour sans dupliquer`() {
        val base = sampleBase()
        // La même base, modifiée ailleurs : la note « Idées » a été enrichie
        val newer = base.map { item ->
            if (item.id == "n3") item.copy(updatedAt = 99_000, blocks = listOf(Block(id = "b9", text = "à jour")))
            else item
        }
        val file = Exporter.toNote36(newer)
        val parsed = Exporter.parseNote36(file, targetParentId = null)
        val result = DocumentMerge.merge(parsed, existing = base, destination = null, newId = nextId)

        assertTrue(result.inserted.isEmpty())
        assertEquals(1, result.replaced.size)
        assertEquals("à jour", result.replaced["n3"]!!.blocks[0].text)
    }
}
