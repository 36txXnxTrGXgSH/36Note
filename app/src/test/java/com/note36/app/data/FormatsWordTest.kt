package com.note36.app.data

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Surligneur, exposant/indice, taille en points, alignement (1.16). */
class FormatsWordTest {

    @Test
    fun `exposant puis indice, une seule position a la fois`() {
        var spans = TextStyles.basculer(emptyList(), 0, 3, Attribut.EXPOSANT)
        assertEquals(listOf(StyleSpan(0, 3, position = 1)), spans)
        spans = TextStyles.basculer(spans, 0, 3, Attribut.INDICE)
        assertEquals(listOf(StyleSpan(0, 3, position = -1)), spans)
        spans = TextStyles.basculer(spans, 0, 3, Attribut.INDICE)
        assertTrue(spans.isEmpty())
    }

    @Test
    fun `le surligneur se pose et se retire sans toucher au reste`() {
        val gras = listOf(StyleSpan(0, 6, bold = true))
        val surligne = TextStyles.apply(gras, 0, 6, null, null, surligneur = 24)
        assertEquals(listOf(StyleSpan(0, 6, bold = true, highlight = 24)), surligne)
        assertEquals(gras, TextStyles.apply(surligne, 0, 6, null, null, retirerSurligneur = true))
    }

    @Test
    fun `une portion qui ne porte qu'un surligneur n'est pas jetee`() {
        assertEquals(listOf(StyleSpan(2, 4, highlight = 3)), TextStyles.apply(emptyList(), 2, 4, null, null, surligneur = 3))
    }

    @Test
    fun `taille en points et cran de taille ne se cumulent pas`() {
        val pt = TextStyles.apply(listOf(StyleSpan(0, 4, sizeStep = 2)), 0, 4, null, null, taillePt = 18)
        assertEquals(listOf(StyleSpan(0, 4, taillePt = 18)), pt)
        val cran = TextStyles.apply(pt, 0, 4, null, 1)
        assertEquals(listOf(StyleSpan(0, 4, sizeStep = 1)), cran)
        assertTrue(TextStyles.apply(pt, 0, 4, null, null, taillePt = 0).isEmpty())
    }

    @Test
    fun `deux portions de surligneurs differents ne fusionnent pas`() {
        val spans = TextStyles.normalize(listOf(StyleSpan(0, 2, highlight = 1), StyleSpan(2, 4, highlight = 2)))
        assertEquals(2, spans.size)
    }

    @Test
    fun `aligner tout un paragraphe ne le coupe pas`() {
        val bloc = Block(id = "p", text = "a\nb")
        val blocs = PageWord.aligner(listOf(bloc), "p", 0, 3, Alignement.CENTRE)
        assertEquals(listOf("CENTRE"), blocs.map { it.alignement })
        assertEquals(listOf<String?>(null), PageWord.aligner(blocs, "p", 0, 3, null).map { it.alignement })
        // Curseur sur la première ligne seulement : elle seule revient à gauche.
        assertEquals(listOf(null, "CENTRE"), PageWord.aligner(blocs, "p", 0, 0, null).map { it.alignement })
    }

    @Test
    fun `aligner une ligne la detache, le reste garde son alignement`() {
        val bloc = Block(id = "p", text = "titre\ncorps\nfin", alignement = "JUSTIFIE")
        val blocs = PageWord.aligner(listOf(bloc), "p", 0, 0, Alignement.CENTRE)
        assertEquals(listOf("titre", "corps\nfin"), blocs.map { it.text })
        assertEquals(listOf("CENTRE", "JUSTIFIE"), blocs.map { it.alignement })
        assertEquals("p", blocs.first().id)
    }

    @Test
    fun `une note sans les nouveaux champs se relit, et un alignement inconnu vaut gauche`() {
        val json = Json { ignoreUnknownKeys = true }
        val anciens = json.decodeFromString(ListSerializer(StyleSpan.serializer()), """[{"start":0,"end":2,"bold":true}]""")
        assertEquals(listOf(StyleSpan(0, 2, bold = true)), anciens)
        assertEquals(null, Alignement.depuis("DIAGONALE"))
    }
}
