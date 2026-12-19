package com.note36.app.data

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/**
 * Champs inconnus des portions et des blocs coupés (D-040) : vecteur commun avec 36Note pour
 * Windows, `vecteurs-communs/portions-inconnus.json` (copie de
 * `tests/vecteurs/communs/portions-inconnus.json` du dépôt Windows, fiche FR-115). Les deux
 * applications doivent rendre exactement les résultats attendus : frappe (`remap`),
 * `normalize`, `basculer`, `apply`, `clear` (« Effacer la mise en forme »), frappe dans une
 * cellule (`setCell`) et `PageWord.couper`. Les champs inconnus se comparent comme des objets
 * JSON (ordre des clés indifférent). Toutes les données sont inventées.
 */
class PortionsInconnusVecteurTest {

    private val json = Json { ignoreUnknownKeys = true }

    private fun vecteur(): JsonObject {
        val url = checkNotNull(javaClass.classLoader?.getResource("vecteurs-communs/portions-inconnus.json")) {
            "vecteurs-communs/portions-inconnus.json absent des ressources de test"
        }
        return json.parseToJsonElement(url.readText()).jsonObject
    }

    private fun portions(e: JsonElement): List<StyleSpan> =
        json.decodeFromJsonElement(ListSerializer(StyleSpan.serializer()), e)

    private fun bloc(e: JsonElement?): Block? =
        if (e == null || e is JsonNull) null else json.decodeFromJsonElement(Block.serializer(), e)

    private fun JsonObject.entier(cle: String): Int = getValue(cle).jsonPrimitive.int
    private fun JsonObject.texte(cle: String): String = getValue(cle).jsonPrimitive.content
    private fun JsonObject.entierOuRien(cle: String): Int? = get(cle)?.jsonPrimitive?.int

    @Test
    fun `vecteur commun avec 36Note Windows`() {
        val cas = vecteur().getValue("cas").jsonArray
        assertTrue("vecteur incomplet : ${cas.size} cas", cas.size >= 20)
        for (element in cas) {
            val c = element.jsonObject
            val nom = c.texte("nom")
            val attendu = { portions(c.getValue("attendu")) }
            when (c.texte("operation")) {
                "remap" -> assertEquals(
                    nom, attendu(),
                    TextStyles.remap(portions(c.getValue("portions")), c.texte("ancien"), c.texte("nouveau")),
                )
                "normalize" -> assertEquals(nom, attendu(), TextStyles.normalize(portions(c.getValue("portions"))))
                "basculer" -> {
                    val attribut = checkNotNull(Attribut.depuis(c.texte("attribut"))) { "$nom : attribut inconnu" }
                    assertEquals(
                        nom, attendu(),
                        TextStyles.basculer(portions(c.getValue("portions")), c.entier("debut"), c.entier("fin"), attribut),
                    )
                }
                "apply" -> {
                    val changement = c.getValue("changement").jsonObject
                    val obtenu = TextStyles.apply(
                        portions(c.getValue("portions")), c.entier("debut"), c.entier("fin"),
                        colorIndex = changement.entierOuRien("couleur"),
                        sizeStep = changement.entierOuRien("cran"),
                        surligneur = changement.entierOuRien("surligneur"),
                        taillePt = changement.entierOuRien("taillePt"),
                    )
                    assertEquals(nom, attendu(), obtenu)
                }
                "clear" -> assertEquals(
                    nom, attendu(),
                    TextStyles.clear(portions(c.getValue("portions")), c.entier("debut"), c.entier("fin")),
                )
                "setCell" -> {
                    val table = json.decodeFromJsonElement(TableData.serializer(), c.getValue("table"))
                    val (ligne, colonne) = c.entier("ligne") to c.entier("colonne")
                    val apres = table.setCell(ligne, colonne, c.texte("valeur"))
                    assertEquals(nom, attendu(), apres.spansAt(ligne, colonne))
                    assertEquals(nom, c.texte("valeur"), apres.rows[ligne][colonne])
                }
                "couper" -> {
                    val origine = checkNotNull(bloc(c["bloc"]))
                    val (avant, apres) = PageWord.couper(origine, c.entier("ligne"))
                    assertEquals("$nom : première moitié", bloc(c["avant"]), avant)
                    val attenduApres = bloc(c["apres"])
                    if (c.getValue("apresIdNeuf").jsonPrimitive.boolean) {
                        assertNotEquals("$nom : la seconde moitié a un nouvel id", origine.id, apres?.id)
                        assertEquals("$nom : seconde moitié", attenduApres?.copy(id = ""), apres?.copy(id = ""))
                    } else {
                        assertEquals("$nom : seconde moitié", attenduApres, apres)
                    }
                }
                else -> fail("$nom : opération inconnue")
            }
        }
    }
}
