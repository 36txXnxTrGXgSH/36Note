package com.note36.app.data

import com.note36.app.data.exchange.DocumentMerge
import com.note36.app.data.exchange.Exporter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Fusion d'une sauvegarde importée et tri des colonnes d'un tableau. */
class MergeAndSortTest {

    private var counter = 0
    private val nextId: () -> String = { "new-${counter++}" }

    private fun note(id: String, title: String, parent: String?, updated: Long, text: String = "") = Item(
        id = id,
        parentId = parent,
        type = ItemType.NOTE,
        title = title,
        updatedAt = updated,
        blocks = listOf(Block(id = "$id-b", text = text))
    )

    private fun folder(id: String, title: String, parent: String? = null, updated: Long = 0) = Item(
        id = id,
        parentId = parent,
        type = ItemType.FOLDER,
        title = title,
        updatedAt = updated
    )

    // ------------------------------------------------------------------ fusion

    @Test
    fun `une note plus recente remplace celle du meme chemin`() {
        val existing = listOf(
            folder("f1", "Travail"),
            note("n1", "Réunion", "f1", updated = 1_000, text = "ancienne version")
        )
        val imported = listOf(
            folder("F", "Travail"),
            note("N", "Réunion", "F", updated = 5_000, text = "nouvelle version")
        )

        val result = DocumentMerge.merge(imported, existing, destination = null, newId = nextId)

        // Le dossier est rejoint, la note existante est remplacée : rien n'est dupliqué
        assertTrue(result.inserted.isEmpty())
        assertEquals(1, result.replaced.size)
        assertEquals("nouvelle version", result.replaced["n1"]!!.blocks[0].text)
        assertEquals("f1", result.replaced["n1"]!!.parentId)
    }

    @Test
    fun `une note plus ancienne est ignoree`() {
        val existing = listOf(note("n1", "Notes", null, updated = 9_000, text = "à jour"))
        val imported = listOf(note("N", "Notes", null, updated = 2_000, text = "périmée"))

        val result = DocumentMerge.merge(imported, existing, newId = nextId)

        assertTrue(result.inserted.isEmpty())
        assertTrue(result.replaced.isEmpty())
        assertEquals(1, result.skipped)
    }

    @Test
    fun `le chemin complet distingue deux notes de meme nom`() {
        val existing = listOf(
            folder("f1", "Travail"),
            folder("f2", "Perso"),
            note("n1", "Budget", "f1", updated = 1_000, text = "budget travail")
        )
        val imported = listOf(
            folder("F", "Perso"),
            note("N", "Budget", "F", updated = 500, text = "budget perso")
        )

        val result = DocumentMerge.merge(imported, existing, newId = nextId)

        // Même nom mais chemin différent : la note est ajoutée, pas fusionnée
        assertEquals(1, result.inserted.size)
        assertEquals("f2", result.inserted[0].parentId)
        assertEquals("budget perso", result.inserted[0].blocks[0].text)
    }

    @Test
    fun `les dossiers de meme chemin fusionnent au lieu de se dupliquer`() {
        val existing = listOf(
            folder("f1", "Recettes"),
            note("n1", "Tarte", "f1", updated = 1_000)
        )
        val imported = listOf(
            folder("F", "Recettes"),
            note("N2", "Gâteau", "F", updated = 3_000)
        )

        val result = DocumentMerge.merge(imported, existing, newId = nextId)

        assertEquals(1, result.inserted.size)
        assertEquals("Gâteau", result.inserted[0].title)
        // La nouvelle note rejoint le dossier existant
        assertEquals("f1", result.inserted[0].parentId)
    }

    @Test
    fun `un element protege n est jamais ecrase`() {
        val lock = LockInfo(salt = "c2Vs", check = "Y2hlY2s=")
        val existing = listOf(
            Item(id = "n1", type = ItemType.NOTE, title = "Secret", updatedAt = 1_000, lock = lock, lockOwnerId = "n1")
        )
        val imported = listOf(note("N", "Secret", null, updated = 9_000, text = "remplaçant"))

        val result = DocumentMerge.merge(imported, existing, newId = nextId)

        assertTrue(result.replaced.isEmpty())
        assertEquals(1, result.inserted.size)
        assertEquals("Secret (importé)", result.inserted[0].title)
    }

    @Test
    fun `import dans un dossier de destination`() {
        val existing = listOf(folder("dest", "Archives"))
        val imported = listOf(note("N", "Compte rendu", null, updated = 1_000))

        val result = DocumentMerge.merge(imported, existing, destination = "dest", newId = nextId)

        assertEquals(1, result.inserted.size)
        assertEquals("dest", result.inserted[0].parentId)
    }

    @Test
    fun `une vieille sauvegarde n ecrase pas les notes plus recentes`() {
        // Sauvegarde faite hier, puis passée par le fichier .36note comme dans l'application
        val backup = listOf(note("n1", "Journal", null, updated = 1_000, text = "version d'hier"))
        val fileContent = Exporter.toNote36(backup)
        val parsed = Exporter.parseNote36(fileContent, targetParentId = null)

        val existing = listOf(note("local", "Journal", null, updated = 9_000, text = "version d'aujourd'hui"))
        val result = DocumentMerge.merge(parsed, existing, newId = nextId)

        assertTrue(result.inserted.isEmpty())
        assertTrue(result.replaced.isEmpty())
        assertEquals(1, result.skipped)
    }

    @Test
    fun `un dossier protege importe reste dechiffrable`() {
        val lock = LockInfo(salt = "c2Vs", check = "Y2hlY2s=")
        val imported = listOf(
            Item(id = "F", type = ItemType.FOLDER, title = "Privé", lock = lock, lockOwnerId = "F"),
            Item(id = "N", parentId = "F", type = ItemType.NOTE, title = "Secret", encrypted = "eA==", lockOwnerId = "F")
        )

        val result = DocumentMerge.merge(imported, existing = emptyList(), newId = nextId)

        val folder = result.inserted.first { it.isFolder }
        val secret = result.inserted.first { it.isNote }
        // Le renvoi vers le détenteur du mot de passe suit le nouvel identifiant du dossier
        assertEquals(folder.id, secret.lockOwnerId)
        assertEquals(folder.id, folder.lockOwnerId)
        assertEquals(folder.id, secret.parentId)
    }

    @Test
    fun `deux elements de meme nom dans le fichier ne se perdent pas`() {
        val imported = listOf(
            note("A", "Doublon", null, updated = 1_000, text = "ancien"),
            note("B", "Doublon", null, updated = 5_000, text = "récent")
        )

        val result = DocumentMerge.merge(imported, existing = emptyList(), newId = nextId)

        // Les deux sont ajoutées : « Doublon » n'est qu'un titre, pas la preuve d'une même note
        assertEquals(listOf("ancien", "récent"), result.inserted.map { it.blocks[0].text })
        assertTrue(result.replaced.isEmpty())
    }

    @Test
    fun `reimporter le meme fichier protege ne cree pas de copies sans fin`() {
        val lock = LockInfo(salt = "c2Vs", check = "Y2hlY2s=")
        val imported = listOf(
            Item(id = "N", type = ItemType.NOTE, title = "Coffre", encrypted = "eA==", lock = lock, lockOwnerId = "N")
        )

        val first = DocumentMerge.merge(imported, existing = emptyList(), newId = nextId)
        val afterFirst = first.inserted

        val second = DocumentMerge.merge(imported, existing = afterFirst, newId = nextId)
        assertTrue(second.inserted.isEmpty())

        val third = DocumentMerge.merge(imported, existing = afterFirst, newId = nextId)
        assertTrue(third.inserted.isEmpty())
    }

    @Test
    fun `une colonne mixte ne fait pas planter le tri`() {
        val rows = mutableListOf(listOf("Valeur"))
        listOf("12", "n/a", "3", "8 kg", "1x", "9", "10", "11", "2", "7", "13x", "1", "10x", "", "5")
            .forEach { rows += listOf(it) }
        val mixed = TableData(rows = rows, headerRow = true)

        val sorted = mixed.sortByColumn(0, ascending = true)
        assertEquals(mixed.rowCount, sorted.rowCount)
        assertEquals("Valeur", sorted.rows[0][0])
    }

    // ------------------------------------------------------------------ tri des colonnes

    private val table = TableData(
        rows = listOf(
            listOf("Produit", "Quantité"),
            listOf("Vis", "10"),
            listOf("Écrou", "2"),
            listOf("Clou", "9")
        ),
        headerRow = true
    )

    @Test
    fun `tri alphabetique croissant sur une colonne`() {
        val sorted = table.sortByColumn(0, ascending = true)
        assertEquals(listOf("Produit", "Quantité"), sorted.rows[0])
        assertEquals(listOf("Clou", "Écrou", "Vis"), sorted.rows.drop(1).map { it[0] })
    }

    @Test
    fun `tri decroissant`() {
        val sorted = table.sortByColumn(0, ascending = false)
        assertEquals(listOf("Vis", "Écrou", "Clou"), sorted.rows.drop(1).map { it[0] })
    }

    @Test
    fun `les nombres sont tries comme des nombres`() {
        val sorted = table.sortByColumn(1, ascending = true)
        // 2, 9, 10 et non 10, 2, 9 comme le donnerait un tri purement alphabétique
        assertEquals(listOf("2", "9", "10"), sorted.rows.drop(1).map { it[1] })
    }

    @Test
    fun `les cellules vides finissent en bas`() {
        val withHoles = TableData(
            rows = listOf(listOf("Nom"), listOf("b"), listOf(""), listOf("a")),
            headerRow = true
        )
        val sorted = withHoles.sortByColumn(0, ascending = true)
        assertEquals(listOf("a", "b", ""), sorted.rows.drop(1).map { it[0] })
    }

    // ------------------------------------------------------------------ styles des cellules

    @Test
    fun `la mise en forme d une cellule suit le tri des lignes`() {
        // « Vis » est en rouge ; après tri elle change de ligne
        val colored = table.setCellSpans(1, 0, listOf(StyleSpan(0, 3, colorIndex = 1)))
        val sorted = colored.sortByColumn(0, ascending = true)

        val visRow = sorted.rows.indexOfFirst { it[0] == "Vis" }
        assertEquals(listOf(StyleSpan(0, 3, colorIndex = 1)), sorted.spansAt(visRow, 0))
        // Aucune autre cellule n'a hérité de la couleur
        assertEquals(1, sorted.cellSpans.size)
    }

    @Test
    fun `la mise en forme suit le texte modifie dans une cellule`() {
        // Seul le mot « inox » est mis en couleur
        val colored = table
            .setCell(1, 0, "Vis inox")
            .setCellSpans(1, 0, listOf(StyleSpan(4, 8, colorIndex = 2)))

        val edited = colored.setCell(1, 0, "Grosse Vis inox")

        val span = edited.spansAt(1, 0).single()
        assertEquals("inox", "Grosse Vis inox".substring(span.start, span.end))
    }

    @Test
    fun `un style couvrant toute la cellule s etend au texte ajoute`() {
        val colored = table.setCellSpans(1, 0, listOf(StyleSpan(0, 3, colorIndex = 2)))
        val edited = colored.setCell(1, 0, "Vis longue")

        val span = edited.spansAt(1, 0).single()
        assertEquals(0, span.start)
        assertEquals("Vis longue".length, span.end)
    }

    @Test
    fun `supprimer une ligne decale les mises en forme suivantes`() {
        val colored = table.setCellSpans(3, 0, listOf(StyleSpan(0, 4, colorIndex = 3)))
        val removed = colored.removeRow(1)

        assertTrue(removed.spansAt(3, 0).isEmpty())
        assertEquals(1, removed.spansAt(2, 0).size)
    }

    @Test
    fun `supprimer une colonne emporte ses mises en forme`() {
        val colored = table
            .setCellSpans(1, 0, listOf(StyleSpan(0, 3, colorIndex = 1)))
            .setCellSpans(1, 1, listOf(StyleSpan(0, 2, colorIndex = 4)))

        val removed = colored.removeColumn(0)
        // La colonne restante conserve son style, décalé en position 0
        assertEquals(1, removed.cellSpans.size)
        assertEquals(4, removed.spansAt(1, 0).single().colorIndex)
    }

    @Test
    fun `un tableau sans entete trie toutes ses lignes`() {
        val plain = TableData(rows = listOf(listOf("c"), listOf("a"), listOf("b")), headerRow = false)
        assertEquals(listOf("a", "b", "c"), plain.sortByColumn(0, true).rows.map { it[0] })
    }
}
