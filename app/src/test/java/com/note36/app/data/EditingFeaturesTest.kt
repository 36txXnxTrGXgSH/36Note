package com.note36.app.data

import com.note36.app.data.exchange.CsvSupport
import com.note36.app.data.exchange.ImportRouter
import com.note36.app.ui.editor.EditorHistory
import com.note36.app.ui.editor.EditorSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Mise en forme du texte, historique d'édition et conversions CSV. */
class EditingFeaturesTest {

    // ------------------------------------------------------------------ styles de texte

    @Test
    fun `application d un style sur une selection`() {
        val spans = TextStyles.apply(emptyList(), start = 6, end = 11, colorIndex = 5, sizeStep = 1)
        assertEquals(1, spans.size)
        assertEquals(6, spans[0].start)
        assertEquals(11, spans[0].end)
        assertEquals(5, spans[0].colorIndex)
        assertEquals(1, spans[0].sizeStep)
    }

    @Test
    fun `un nouveau style decoupe celui qui existait`() {
        val initial = TextStyles.apply(emptyList(), 0, 20, colorIndex = 3, sizeStep = 0)
        val spans = TextStyles.apply(initial, 5, 10, colorIndex = 7, sizeStep = null)

        assertEquals(3, spans.size)
        assertEquals(listOf(0, 5, 10), spans.map { it.start })
        assertEquals(listOf(3, 7, 3), spans.map { it.colorIndex })
    }

    @Test
    fun `le style suit le texte quand on ecrit avant`() {
        val old = "bonjour le monde"
        val spans = TextStyles.apply(emptyList(), 8, 16, colorIndex = 2, sizeStep = 0) // "le monde"
        val new = "salut et bonjour le monde"

        val moved = TextStyles.remap(spans, old, new)
        assertEquals("le monde", new.substring(moved[0].start, moved[0].end))
    }

    @Test
    fun `le style suit le texte quand on efface avant`() {
        val old = "salut et bonjour le monde"
        val spans = TextStyles.apply(emptyList(), 17, 25, colorIndex = 2, sizeStep = 0) // "le monde"
        val new = "bonjour le monde"

        val moved = TextStyles.remap(spans, old, new)
        assertEquals("le monde", new.substring(moved[0].start, moved[0].end))
    }

    @Test
    fun `un style disparait avec le texte qu il couvrait`() {
        val old = "un mot colore ici"
        val spans = TextStyles.apply(emptyList(), 3, 13, colorIndex = 4, sizeStep = 0)
        val new = "un ici"
        assertTrue(TextStyles.remap(spans, old, new).isEmpty())
    }

    @Test
    fun `effacer le style d une portion`() {
        val initial = TextStyles.apply(emptyList(), 0, 10, colorIndex = 3, sizeStep = 2)
        val cleared = TextStyles.clear(initial, 2, 5)
        assertEquals(listOf(0 to 2, 5 to 10), cleared.map { it.start to it.end })
    }

    @Test
    fun `changer la taille d une selection preserve les couleurs de chaque morceau`() {
        val initial = TextStyles.apply(
            TextStyles.apply(emptyList(), 0, 3, colorIndex = 1, sizeStep = 0),
            3, 6, colorIndex = 2, sizeStep = 0
        )
        // Agrandir toute la ligne ne doit pas repeindre la seconde moitié
        val enlarged = TextStyles.apply(initial, 0, 6, colorIndex = null, sizeStep = 1)

        assertEquals(2, enlarged.size)
        assertEquals(listOf(1, 2), enlarged.map { it.colorIndex })
        assertTrue(enlarged.all { it.sizeStep == 1 })
    }

    @Test
    fun `changer la couleur d une selection preserve les tailles de chaque morceau`() {
        val initial = TextStyles.apply(
            TextStyles.apply(emptyList(), 0, 4, colorIndex = null, sizeStep = 2),
            4, 8, colorIndex = null, sizeStep = -1
        )
        val recolored = TextStyles.apply(initial, 0, 8, colorIndex = 6, sizeStep = null)

        assertEquals(listOf(2, -1), recolored.map { it.sizeStep })
        assertTrue(recolored.all { it.colorIndex == 6 })
    }

    // ------------------------------------------------------------------ historique

    @Test
    fun `annuler puis retablir une frappe`() {
        val start = EditorSnapshot("Titre", listOf(Block(id = "b", text = "a")))
        val history = EditorHistory(start)
        assertFalse(history.canUndo)

        val typed = EditorSnapshot("Titre", listOf(Block(id = "b", text = "ab")))
        history.record(typed, now = 10_000, touchedBlockId = "b")
        assertTrue(history.canUndo)

        assertEquals(start, history.undo())
        assertTrue(history.canRedo)
        assertEquals(typed, history.redo())
    }

    @Test
    fun `les frappes rapprochees sont regroupees`() {
        val history = EditorHistory(EditorSnapshot("T", listOf(Block(id = "b", text = ""))))
        history.record(EditorSnapshot("T", listOf(Block(id = "b", text = "b"))), 1_000, "b")
        history.record(EditorSnapshot("T", listOf(Block(id = "b", text = "bo"))), 1_200, "b")
        history.record(EditorSnapshot("T", listOf(Block(id = "b", text = "bon"))), 1_400, "b")

        // Une seule annulation ramène au texte vide
        assertEquals("", history.undo()!!.blocks[0].text)
        assertFalse(history.canUndo)
    }

    @Test
    fun `une pause cree une nouvelle etape`() {
        val history = EditorHistory(EditorSnapshot("T", listOf(Block(id = "b", text = ""))))
        history.record(EditorSnapshot("T", listOf(Block(id = "b", text = "un"))), 1_000, "b")
        history.record(EditorSnapshot("T", listOf(Block(id = "b", text = "un deux"))), 9_000, "b")

        assertEquals("un", history.undo()!!.blocks[0].text)
        assertEquals("", history.undo()!!.blocks[0].text)
        assertNull(history.undo())
    }

    @Test
    fun `une saisie ininterrompue reste decoupee en plusieurs etapes`() {
        val history = EditorHistory(EditorSnapshot("T", listOf(Block(id = "b", text = ""))))
        // Frappe continue pendant 30 secondes, sans pause dépassant la fenêtre de fusion
        var text = ""
        var clock = 0L
        repeat(60) {
            clock += 500
            text += "x"
            history.record(EditorSnapshot("T", listOf(Block(id = "b", text = text))), clock, "b")
        }

        // Une annulation ne doit pas ramener au texte vide d'un seul coup
        val afterOneUndo = history.undo()!!.blocks[0].text
        assertTrue(afterOneUndo.isNotEmpty())
        assertTrue(afterOneUndo.length < text.length)
    }

    // ------------------------------------------------------------------ CSV

    @Test
    fun `import csv en tableau`() {
        val csv = "Nom,Quantité,Prix\nVis,12,3.50\n\"Écrou, inox\",8,1.20\n"
        val rows = CsvSupport.parse(csv)

        assertEquals(3, rows.size)
        assertEquals(listOf("Nom", "Quantité", "Prix"), rows[0])
        assertEquals(listOf("Vis", "12", "3.50"), rows[1])
        // La virgule protégée par des guillemets ne crée pas de colonne
        assertEquals(listOf("Écrou, inox", "8", "1.20"), rows[2])
    }

    @Test
    fun `csv a point-virgule reconnu`() {
        val rows = CsvSupport.parse("a;b;c\n1;2;3\n")
        assertEquals(listOf("a", "b", "c"), rows[0])
        assertEquals(listOf("1", "2", "3"), rows[1])
    }

    @Test
    fun `le routeur transforme un csv en note avec tableau`() {
        val outcome = ImportRouter.route("Nom,Prix\nVis,3\nClou,2\n".toByteArray(), "stock.csv")
        assertTrue(outcome is ImportRouter.Outcome.Note)
        val blocks = (outcome as ImportRouter.Outcome.Note).parsed.blocks
        assertEquals(BlockType.TABLE, blocks[0].type)
        assertEquals(3, blocks[0].table!!.rowCount)
        assertEquals(2, blocks[0].table!!.colCount)
    }

    @Test
    fun `export csv d une note contenant un tableau`() {
        val blocks = listOf(
            Block(type = BlockType.TEXT, text = "Inventaire"),
            Block(
                type = BlockType.TABLE,
                table = TableData(rows = listOf(listOf("Nom", "Prix"), listOf("Écrou, inox", "1.20")))
            )
        )
        assertTrue(CsvSupport.hasTable(blocks))

        val csv = CsvSupport.blocksToCsv(blocks)
        assertTrue(csv.contains("Nom,Prix"))
        // Une valeur contenant une virgule est protégée par des guillemets
        assertTrue(csv.contains("\"Écrou, inox\",1.20"))

        // Aller-retour : ce qui est exporté se réimporte à l'identique
        val reparsed = CsvSupport.parse(csv)
        assertEquals(listOf("Écrou, inox", "1.20"), reparsed[1])
    }

    @Test
    fun `pas d export csv sans tableau`() {
        assertFalse(CsvSupport.hasTable(listOf(Block(type = BlockType.TEXT, text = "juste du texte"))))
    }
}
