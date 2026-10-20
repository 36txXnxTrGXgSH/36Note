package com.note36.app.data

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Gras, italique, souligné, barré : la règle des traitements de texte, et la compatibilité. */
class GrasItaliqueTest {

    @Test
    fun `basculer met en gras une portion qui ne l'est pas`() {
        val spans = TextStyles.basculer(emptyList(), 0, 7, Attribut.GRAS)
        assertEquals(listOf(StyleSpan(0, 7, bold = true)), spans)
    }

    @Test
    fun `basculer retire le gras d'une portion entierement en gras`() {
        val gras = listOf(StyleSpan(0, 16, bold = true))
        assertEquals(listOf(StyleSpan(0, 3, bold = true), StyleSpan(7, 16, bold = true)),
            TextStyles.basculer(gras, 3, 7, Attribut.GRAS))
    }

    @Test
    fun `une portion en partie en gras passe entierement en gras`() {
        val partiel = listOf(StyleSpan(0, 4, bold = true))
        assertFalse(TextStyles.entierementEn(partiel, 0, 10, Attribut.GRAS))
        assertEquals(listOf(StyleSpan(0, 10, bold = true)), TextStyles.basculer(partiel, 0, 10, Attribut.GRAS))
    }

    @Test
    fun `deux portions en gras qui se suivent couvrent l'intervalle`() {
        val spans = listOf(StyleSpan(0, 5, bold = true, colorIndex = 2), StyleSpan(5, 9, bold = true))
        assertTrue(TextStyles.entierementEn(spans, 0, 9, Attribut.GRAS))
        assertFalse(TextStyles.entierementEn(spans, 0, 10, Attribut.GRAS))
    }

    @Test
    fun `les attributs se cumulent et survivent a un changement de couleur`() {
        var spans = TextStyles.basculer(emptyList(), 0, 5, Attribut.ITALIQUE)
        spans = TextStyles.basculer(spans, 0, 5, Attribut.SOULIGNE)
        spans = TextStyles.basculer(spans, 0, 5, Attribut.BARRE)
        spans = TextStyles.apply(spans, 0, 5, colorIndex = 4, sizeStep = null)
        assertEquals(listOf(StyleSpan(0, 5, colorIndex = 4, italic = true, underline = true, strike = true)), spans)
    }

    @Test
    fun `retirer le dernier attribut efface la portion`() {
        val spans = TextStyles.basculer(listOf(StyleSpan(0, 5, strike = true)), 0, 5, Attribut.BARRE)
        assertTrue(spans.isEmpty())
    }

    @Test
    fun `effacer le style retire aussi le gras`() {
        assertTrue(TextStyles.clear(listOf(StyleSpan(0, 5, bold = true, italic = true)), 0, 5).isEmpty())
    }

    @Test
    fun `le texte tape apres un mot en gras herite du gras`() {
        val spans = TextStyles.remap(listOf(StyleSpan(0, 7, bold = true)), "bonjour", "bonjour!")
        assertEquals(listOf(StyleSpan(0, 8, bold = true)), spans)
    }

    @Test
    fun `une note ecrite avant la 1_14 se relit sans gras`() {
        val json = Json { ignoreUnknownKeys = true }
        val anciens = json.decodeFromString(ListSerializer(StyleSpan.serializer()), """[{"start":0,"end":3,"colorIndex":2,"sizeStep":1}]""")
        assertEquals(listOf(StyleSpan(0, 3, colorIndex = 2, sizeStep = 1)), anciens)
        assertFalse(anciens.first().bold)
    }
}
