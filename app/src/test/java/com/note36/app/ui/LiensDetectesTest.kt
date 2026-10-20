package com.note36.app.ui

import com.note36.app.ui.common.findLinks
import com.note36.app.ui.common.findUrls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** « Liens détectés » : des adresses web, et pas des périodes prises pour des numéros. */
class LiensDetectesTest {

    @Test
    fun `les periodes d'un tableau ne sont pas des liens`() {
        listOf(
            "2018 - 01/2024", "/ - 06/2022", "07/2022 - 12/2022", "12/2018 - /", "2022 - 07/2023",
            "01/2023 - 10/2024", "2018 - /", " - 22/03/2023", "/2022 -08/"
        ).forEach { assertEquals(it, emptyList<String>(), findLinks(it)) }
    }

    @Test
    fun `les vrais numeros restent cliquables dans le texte`() {
        assertEquals(listOf("06 12 34 56 78"), findLinks("Appeler le 06 12 34 56 78 demain"))
        assertEquals(listOf("+33 6 12 34 56 78"), findLinks("+33 6 12 34 56 78"))
        assertEquals(listOf("0612345678"), findLinks("tel 0612345678."))
        assertEquals(listOf("06.12.34.56.78"), findLinks("06.12.34.56.78"))
    }

    @Test
    fun `la liste des liens ne retient que les adresses web`() {
        val texte = "Voir https://exemple.fr/page et www.36note.fr, écrire à a@b.fr ou appeler 06 12 34 56 78 (2018 - 01/2024)"
        assertEquals(listOf("https://exemple.fr/page", "www.36note.fr"), findUrls(texte))
        assertTrue(findLinks(texte).containsAll(listOf("a@b.fr", "06 12 34 56 78")))
    }
}
