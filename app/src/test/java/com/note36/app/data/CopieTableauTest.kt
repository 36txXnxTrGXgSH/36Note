package com.note36.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Copier-coller de cellules de tableau (1.19). */
class CopieTableauTest {

    private val table = TableData(
        rows = listOf(listOf("BTS", "Note"), listOf("Alice Martin", "12"), listOf("Bruno", "15")),
        headerRow = true,
        cellSpans = mapOf("1:0" to listOf(StyleSpan(0, 12, colorIndex = 1, bold = true)))
    )

    @Test
    fun `extraire recale les cellules et leur mise en forme`() {
        val sous = CopieTableau.extraire(table, CopieTableau.Rectangle.entre(2 to 1, 1 to 0))
        assertEquals(listOf(listOf("Alice Martin", "12"), listOf("Bruno", "15")), sous.rows)
        assertEquals(listOf(StyleSpan(0, 12, colorIndex = 1, bold = true)), sous.spansAt(0, 0))
        // Le rectangle ne commence pas à la 1re ligne : plus de ligne d'en-tête.
        assertEquals(false, sous.headerRow)
    }

    @Test
    fun `le texte tabule s'ecrit et se relit a l'identique, guillemets et retours compris`() {
        val difficile = TableData(rows = listOf(listOf("a\tb", "dit \"oui\""), listOf("deux\nlignes", "")), headerRow = false)
        val texte = CopieTableau.versTexte(difficile)
        assertEquals(difficile.rows, CopieTableau.depuisTexte(texte))
    }

    @Test
    fun `un texte sans tabulation n'est pas un tableau`() {
        assertNull(CopieTableau.depuisTexte("simple phrase"))
        assertNull(CopieTableau.depuisTexte("une\nliste"))
        assertEquals(listOf(listOf("a", "b")), CopieTableau.depuisTexte("a\tb\r\n"))
    }

    @Test
    fun `le html garde couleur, gras et ligne d'en-tete`() {
        val html = CopieTableau.versHtml(table) { "#E57373" }
        assertTrue(html, html.startsWith("<table"))
        assertTrue(html, "<th>BTS</th>" in html)
        assertTrue(html, "<td style=\"color:#E57373\"><b>Alice Martin</b></td>" in html)
        assertTrue(CopieTableau.versHtml(TableData(rows = listOf(listOf("<x>", "&")), headerRow = false)) { "" }.contains("&lt;x&gt;"))
    }

    @Test
    fun `coller agrandit le tableau et retire la mise en forme ecrasee`() {
        val collee = CopieTableau.coller(table, 1, 1, listOf(listOf("A", "B"), listOf("C", "D"), listOf("E", "F")))
        assertEquals(listOf("Alice Martin", "A", "B"), collee.rows[1])
        assertEquals(listOf("", "E", "F"), collee.rows[3])
        assertEquals(4, collee.rowCount)
        assertEquals(3, collee.colCount)
        // La cellule 1:0 n'est pas touchée : sa couleur reste.
        assertEquals(1, collee.spansAt(1, 0).single().colorIndex)
        val ecrasee = CopieTableau.coller(table, 1, 0, listOf(listOf("X")))
        assertTrue(ecrasee.spansAt(1, 0).isEmpty())
    }
}
