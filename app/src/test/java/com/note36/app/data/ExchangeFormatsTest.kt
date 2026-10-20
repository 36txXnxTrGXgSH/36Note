package com.note36.app.data

import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.MarkdownImporter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Vérifie les formats d'échange : Markdown, texte Google Keep et fichier .36note.
 * Ces tests s'exécutent sur la JVM (`./gradlew testDebugUnitTest`).
 */
class ExchangeFormatsTest {

    private val sampleBlocks = listOf(
        Block(id = "b1", type = BlockType.TEXT, text = "Voici un paragraphe avec https://exemple.fr"),
        Block(id = "b2", type = BlockType.BULLET, text = "premier\ndeuxième"),
        Block(id = "b3", type = BlockType.NUMBERED, text = "un\ndeux\ntrois"),
        Block(
            id = "b4",
            type = BlockType.TABLE,
            table = TableData(
                rows = listOf(
                    listOf("Colonne A", "Colonne B"),
                    listOf("a|b", "valeur 2")
                ),
                headerRow = true
            )
        )
    )

    private val note = Item(
        id = "note-1",
        type = ItemType.NOTE,
        title = "Ma note",
        blocks = sampleBlocks,
        updatedAt = 1_700_000_000_000
    )

    @Test
    fun `aller-retour markdown conserve le contenu`() {
        val markdown = Exporter.noteToMarkdown(note, sampleBlocks)
        val parsed = MarkdownImporter.parse(markdown)

        assertEquals("Ma note", parsed.title)

        // La signature « _36Note — date_ » ne doit pas revenir comme contenu
        assertTrue(parsed.blocks.none { it.text.contains("36Note —") })

        val types = parsed.blocks.map { it.type }
        assertEquals(listOf(BlockType.TEXT, BlockType.BULLET, BlockType.NUMBERED, BlockType.TABLE), types)

        assertEquals("Voici un paragraphe avec https://exemple.fr", parsed.blocks[0].text)
        assertEquals("premier\ndeuxième", parsed.blocks[1].text)
        assertEquals("un\ndeux\ntrois", parsed.blocks[2].text)

        val table = parsed.blocks[3].table
        assertNotNull(table)
        assertEquals(2, table!!.rowCount)
        assertEquals(2, table.colCount)
        assertEquals("Colonne A", table.rows[0][0])
        // Le « | » à l'intérieur d'une cellule ne doit pas créer de colonne fantôme
        assertEquals("a|b", table.rows[1][0])
        assertEquals("valeur 2", table.rows[1][1])
    }

    @Test
    fun `deux listes numerotees redemarrent a 1`() {
        val blocks = listOf(
            Block(id = "n1", type = BlockType.NUMBERED, text = "a\nb"),
            Block(id = "n2", type = BlockType.NUMBERED, text = "c\nd")
        )
        val markdown = Exporter.blocksToMarkdown(blocks)
        assertTrue(markdown.contains("1. a"))
        assertTrue(markdown.contains("2. b"))
        assertTrue(markdown.contains("1. c"))
        assertTrue(markdown.contains("2. d"))
    }

    @Test
    fun `texte google keep garde la mise en forme`() {
        val keep = Exporter.noteToKeepText(note, sampleBlocks)
        assertTrue(keep.startsWith("Ma note"))
        assertTrue(keep.contains("• premier"))
        assertTrue(keep.contains("1. un"))
        assertTrue(keep.contains("Colonne A"))
    }

    @Test
    fun `import d un texte google keep colle`() {
        val pasted = """
            Courses

            • pain
            • lait

            1. appeler Marc
            2. réserver
        """.trimIndent()

        val parsed = MarkdownImporter.parse(pasted)
        assertEquals(listOf(BlockType.TEXT, BlockType.BULLET, BlockType.NUMBERED), parsed.blocks.map { it.type })
        assertEquals("pain\nlait", parsed.blocks[1].text)
        assertEquals("appeler Marc\nréserver", parsed.blocks[2].text)
    }

    @Test
    fun `fichier 36note se reimporte avec son arborescence`() {
        val folder = Item(id = "f1", type = ItemType.FOLDER, title = "Voyages")
        val child = Item(id = "n2", parentId = "f1", type = ItemType.NOTE, title = "Rome", blocks = sampleBlocks)
        val all = listOf(folder, child)

        val payload = Exporter.toNote36(Exporter.subtree(folder, all))
        val imported = Exporter.parseNote36(payload, targetParentId = null)

        assertEquals(2, imported.size)
        val importedFolder = imported.first { it.isFolder }
        val importedNote = imported.first { it.isNote }
        assertNull(importedFolder.parentId)
        assertEquals(importedFolder.id, importedNote.parentId)
        // Les identifiants sont renumérotés pour éviter les collisions
        assertTrue(importedFolder.id != "f1")
        assertEquals("Rome", importedNote.title)
        assertEquals(4, importedNote.blocks.size)
    }

    @Test
    fun `une note protegee par son dossier exporte aussi le dossier`() {
        val lock = LockInfo(salt = "c2Vs", check = "Y2hlY2s=")
        val folder = Item(id = "f1", type = ItemType.FOLDER, title = "Privé", lock = lock, lockOwnerId = "f1")
        val note = Item(
            id = "n1",
            parentId = "f1",
            type = ItemType.NOTE,
            title = "Secret",
            encrypted = "Y2hpZmZyZQ==",
            lockOwnerId = "f1"
        )
        val exported = Exporter.subtree(note, listOf(folder, note))

        // Sans le dossier détenteur du mot de passe, le destinataire ne pourrait jamais déchiffrer
        assertEquals(2, exported.size)
        val imported = Exporter.parseNote36(Exporter.toNote36(exported), targetParentId = null)
        val owner = imported.first { it.isFolder }
        val secret = imported.first { it.isNote }
        assertNotNull(owner.lock)
        assertEquals(owner.id, secret.lockOwnerId)
        assertEquals(owner.id, secret.parentId)
    }

    @Test
    fun `un texte vide n est pas importe`() {
        assertTrue(MarkdownImporter.parse("   \n\n  ").blocks.isEmpty())
    }
}
