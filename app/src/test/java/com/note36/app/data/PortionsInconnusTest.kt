package com.note36.app.data

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Champs inconnus d'une portion (D-040) : ils font partie de son style. Une version plus récente
 * a posé, disons, `"police":"Mono"` ; ce téléphone ne sait pas l'afficher, mais ni une frappe,
 * ni une mise en forme, ni « Effacer » ne doivent le perdre ou l'étendre à une autre portion.
 */
class PortionsInconnusTest {

    private val police = JsonObject(mapOf("police" to JsonPrimitive("Mono")))
    private val autrePolice = JsonObject(mapOf("police" to JsonPrimitive("Serif")))

    @Test
    fun `une portion qui ne porte qu un champ inconnu survit a une frappe`() {
        // Scénario 1 de la revue : jetée par `normalize` (isEmpty) à la première frappe.
        val portions = TextStyles.remap(listOf(StyleSpan(0, 3, inconnus = police)), "abcdef", "abcdefg")
        assertEquals(listOf(StyleSpan(0, 3, inconnus = police)), portions)
        assertTrue(!StyleSpan(0, 3, inconnus = police).isEmpty)
        assertTrue(StyleSpan(3, 3, inconnus = police).isEmpty)
    }

    @Test
    fun `deux portions ne fusionnent que si leurs champs inconnus sont egaux`() {
        // Scénario 2 : l'attribut de la première s'étendait à la seconde, celui de la seconde disparaissait.
        val differentes = listOf(StyleSpan(0, 3, bold = true, inconnus = police), StyleSpan(3, 6, bold = true))
        assertEquals(differentes, TextStyles.normalize(differentes))
        val deuxPolices = listOf(
            StyleSpan(0, 3, bold = true, inconnus = police),
            StyleSpan(3, 6, bold = true, inconnus = autrePolice),
        )
        assertEquals(deuxPolices, TextStyles.normalize(deuxPolices))
        // Égaux (ordre des clés indifférent) : fusion, comme avant.
        val a = Json.parseToJsonElement("""{"futur":{"x":1,"y":[2]},"autre":true}""") as JsonObject
        val b = Json.parseToJsonElement("""{"autre":true,"futur":{"y":[2],"x":1}}""") as JsonObject
        assertEquals(
            listOf(StyleSpan(0, 6, bold = true, inconnus = a)),
            TextStyles.normalize(listOf(StyleSpan(0, 3, bold = true, inconnus = a), StyleSpan(3, 6, bold = true, inconnus = b))),
        )
        // Sans champ inconnu : inchangé.
        assertEquals(
            listOf(StyleSpan(0, 6, bold = true)),
            TextStyles.normalize(listOf(StyleSpan(0, 3, bold = true), StyleSpan(3, 6, bold = true))),
        )
    }

    @Test
    fun `gras et couleur gardent les champs inconnus de la portion`() {
        // Scénario 3 : « Gras » recréait le morceau sans eux.
        val gras = TextStyles.basculer(listOf(StyleSpan(0, 6, bold = true, inconnus = police)), 0, 6, Attribut.GRAS)
        assertEquals(listOf(StyleSpan(0, 6, inconnus = police)), gras)
        val remis = TextStyles.basculer(gras, 0, 6, Attribut.GRAS)
        assertEquals(listOf(StyleSpan(0, 6, bold = true, inconnus = police)), remis)
        // Couleur sur une partie : chaque morceau garde les champs de la portion d'où il vient,
        // et le texte qui n'en portait pas n'en reçoit pas.
        val couleur = TextStyles.apply(listOf(StyleSpan(0, 4, italic = true, inconnus = police)), 2, 6, 5, null)
        assertEquals(
            listOf(
                StyleSpan(0, 2, italic = true, inconnus = police),
                StyleSpan(2, 4, colorIndex = 5, italic = true, inconnus = police),
                StyleSpan(4, 6, colorIndex = 5),
            ),
            couleur,
        )
    }

    @Test
    fun `effacer la mise en forme conserve les champs inconnus`() {
        val portions = listOf(StyleSpan(0, 6, bold = true, colorIndex = 3, inconnus = police), StyleSpan(6, 9, italic = true))
        assertEquals(
            listOf(
                StyleSpan(0, 2, bold = true, colorIndex = 3, inconnus = police),
                StyleSpan(2, 6, inconnus = police),
            ),
            TextStyles.clear(portions, 2, 9),
        )
        // Rien d'inconnu : effacer efface tout, comme avant.
        assertEquals(emptyList<StyleSpan>(), TextStyles.clear(listOf(StyleSpan(0, 6, bold = true)), 0, 6))
    }

    @Test
    fun `une frappe dans une cellule garde les champs inconnus de ses portions`() {
        val table = TableData(
            rows = listOf(listOf("abcdef", "x")),
            cellSpans = mapOf(
                "0:0" to listOf(StyleSpan(0, 3, inconnus = police), StyleSpan(3, 6, bold = true, inconnus = autrePolice))
            ),
        )
        val apres = table.setCell(0, 0, "abcdefg")
        assertEquals(
            listOf(StyleSpan(0, 3, inconnus = police), StyleSpan(3, 7, bold = true, inconnus = autrePolice)),
            apres.spansAt(0, 0),
        )
    }

    @Test
    fun `bloc coupe - la premiere moitie garde les inconnus du bloc, la seconde non`() {
        val champ = JsonObject(mapOf("champFutur" to JsonPrimitive("bloc")))
        val bloc = Block(
            id = "b", text = "un\ndeux",
            spans = listOf(StyleSpan(0, 2, inconnus = police), StyleSpan(3, 7, bold = true, inconnus = autrePolice)),
            inconnus = champ,
        )
        val (avant, apres) = PageWord.couper(bloc, 1)
        assertEquals(champ, avant?.inconnus)
        assertEquals("b", avant?.id)
        assertEquals(listOf(StyleSpan(0, 2, inconnus = police)), avant?.spans)
        assertEquals(AUCUN_INCONNU, apres?.inconnus)
        assertEquals(listOf(StyleSpan(0, 4, bold = true, inconnus = autrePolice)), apres?.spans)
        assertNull(PageWord.couper(bloc, 0).first)
    }

    @Test
    fun `une portion a champ inconnu se reecrit telle quelle apres une frappe`() {
        val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
        val texte = """{"id":"b","type":"TEXT","text":"abcdef","spans":[{"start":0,"end":3,"police":"Mono"}]}"""
        val bloc = json.lireAvecInconnus(Block.serializer(), texte)
        val tape = bloc.copy(text = "abcdefg", spans = TextStyles.remap(bloc.spans, bloc.text, "abcdefg"))
        val ecrit = json.encodeToString(Block.serializer(), tape)
        assertTrue(ecrit, ecrit.contains(""""police":"Mono""""))
    }
}
