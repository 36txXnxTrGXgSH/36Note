package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import java.math.BigDecimal
import java.util.Random
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Empreinte canonique (fiche FR-073 du dépôt Windows) : le téléphone doit trouver, au caractère
 * près, la forme canonique et l'empreinte que 36Note pour Windows a calculées pour chacun des
 * vecteurs de `vecteurs-rust/empreintes.json` (copie de `tests/vecteurs/rust/empreintes.json`
 * du dépôt Windows). Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class EmpreinteTest {

    private val lecteur = Json { ignoreUnknownKeys = true }

    private fun vecteurs(): List<JsonObject> {
        val texte = checkNotNull(javaClass.classLoader?.getResource("vecteurs-rust/empreintes.json")) {
            "vecteurs-rust/empreintes.json absent des ressources de test"
        }.readText(Charsets.UTF_8)
        val racine = Json.parseToJsonElement(texte.removePrefix("﻿")).jsonObject
        assertEquals(1, racine.getValue("format").jsonPrimitive.content.toInt())
        return racine.getValue("cas").jsonArray.map { it.jsonObject }
    }

    private fun JsonObject.texte(cle: String) = getValue(cle).jsonPrimitive.content

    @Test
    fun `les vecteurs de Windows sont reproduits exactement`() {
        val cas = vecteurs()
        assertEquals(27, cas.size)
        val parNom = mutableMapOf<String, String>()
        var parItem = 0
        var parArbre = 0
        for (c in cas) {
            val nom = c.texte("nom")
            val entree = c.texte("entreeTexte")
            val forme = c.texte("formeCanonique")
            val empreinte = c.texte("empreinte")
            assertEquals("SHA-256 du cas $nom", empreinte, Empreinte.sha256(forme))

            if (!c.getValue("champsInconnus").jsonPrimitive.boolean) {
                // Le chemin réel du téléphone : l'élément relu comme 36note.json, puis canonisé.
                val item = lecteur.decodeFromString(Item.serializer(), entree)
                assertEquals("forme canonique du cas $nom", forme, Empreinte.formeCanonique(item))
                assertEquals("empreinte du cas $nom", empreinte, Empreinte.de(item))
                parItem++
            }
            if (c.getValue("entreeComplete").jsonPrimitive.boolean) {
                // Champs que l'Item d'Android ne garde pas : canonisés sur l'arbre JSON lui-même.
                val arbre = Json.parseToJsonElement(entree).jsonObject
                val sansOuverture = JsonObject(arbre - Empreinte.CHAMP_IGNORE)
                assertEquals("arbre du cas $nom", forme, Empreinte.formeCanonique(sansOuverture))
                parArbre++
            }
            c["memeEmpreinteQue"]?.jsonPrimitive?.content?.let { autre ->
                assertEquals("cas $nom comparé à $autre", parNom[autre], empreinte)
            }
            assertTrue("cas $nom en double", parNom.put(nom, empreinte) == null)
        }
        assertEquals(25, parItem)
        assertTrue(parArbre >= 3)
    }

    @Test
    fun `meme reglage json que le depot`() {
        val app = ApplicationProvider.getApplicationContext<com.note36.app.Note36App>()
        val item = Item(
            id = "n", title = "Réglage", expiresAt = null,
            blocks = listOf(
                Block(
                    id = "b", type = BlockType.IMAGE,
                    image = ImageRef(id = "i", key = "k", scale = 0.35f, largeurTelephone = 0.15f)
                )
            )
        )
        assertEquals(
            app.repository.json.encodeToString(Item.serializer(), item),
            Empreinte.json.encodeToString(Item.serializer(), item)
        )
    }

    @Test
    fun `forme canonique ecrite a la main`() {
        val attendue = "{\"blocks\":[],\"colorIndex\":0,\"createdAt\":0,\"encrypted\":null," +
            "\"expiresAt\":null,\"id\":\"n1\",\"imageIds\":[],\"lock\":null,\"lockOwnerId\":null," +
            "\"parentId\":null,\"pinned\":false,\"position\":0,\"title\":\"\",\"type\":\"NOTE\"," +
            "\"updatedAt\":0}"
        assertEquals(attendue, Empreinte.formeCanonique(Item(id = "n1")))
        assertEquals(Empreinte.sha256(attendue), Empreinte.de(Item(id = "n1")))
        assertEquals(
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            Empreinte.sha256("")
        )
    }

    @Test
    fun `openedAt sans effet, autre champ pris en compte`() {
        val a = Item(id = "n", openedAt = 1)
        assertEquals(Empreinte.de(a), Empreinte.de(a.copy(openedAt = 1_799_999_999_999)))
        assertNotEquals(Empreinte.de(a), Empreinte.de(a.copy(updatedAt = 1)))
        assertFalse(Empreinte.formeCanonique(a).contains("openedAt"))
    }

    @Test
    fun `rotation d une image change l empreinte`() {
        val bloc = Block(id = "b", type = BlockType.IMAGE, image = ImageRef(id = "i", key = "k", version = 1))
        val note = Item(id = "n", blocks = listOf(bloc))
        val tournee = note.copy(blocks = listOf(bloc.copy(image = bloc.image!!.copy(version = 2))))
        assertNotEquals(Empreinte.de(note), Empreinte.de(tournee))
    }

    @Test
    fun `chaines echappees au minimum`() {
        fun forme(texte: String) = Empreinte.formeCanonique(kotlinx.serialization.json.JsonPrimitive(texte))
        assertEquals("\"\\\"\\\\/\"", forme("\"\\/"))
        assertEquals("\"\\b\\f\\n\\r\\t\"", forme("\b\u000C\n\r\t"))
        assertEquals("\"\\u0000\\u0001\\u000b\\u001b\\u001f\"", forme("\u0000\u0001\u000B\u001B\u001F"))
        assertEquals("\"\u007F ﻿é😀\"", forme("\u007F ﻿é😀"))
    }

    @Test
    fun `cles triees par points de code et non par unites UTF-16`() {
        val arbre = Json.parseToJsonElement(
            "{\"😀\":1,\"｡\":2,\"é\":3,\"zèbre\":4,\"zebra\":5,\"Zoo\":6,\"\":7}"
        )
        assertEquals(
            "{\"\":7,\"Zoo\":6,\"zebra\":5,\"zèbre\":4,\"é\":3,\"｡\":2,\"😀\":1}",
            Empreinte.formeCanonique(arbre)
        )
        // String.compareTo aurait mis l'émoji (U+D83D…) avant U+FF61.
        assertTrue("😀" < "｡")
    }

    @Test
    fun `nombres`() {
        mapOf(0f to "0", -0f to "0", 0.15f to "0.15", 0.35f to "0.35", 1f to "1", 1.5f to "1.5",
            0.1f to "0.1", 1.0e-5f to "0.00001", 123_456_790f to "123456790", Float.NaN to "null")
            .forEach { (valeur, attendu) -> assertEquals("$valeur", attendu, Empreinte.plusCourt(valeur)) }
        mapOf("0" to "0", "-42" to "-42", "9007199254740993" to "9007199254740993",
            "18446744073709551615" to "18446744073709551615", "2.50" to "2.5", "100.0" to "100",
            "1e2" to "100", "-0.0" to "0", "0.30000000000000004" to "0.30000000000000004",
            "1e21" to "1000000000000000000000", "1e-7" to "0.0000001")
            .forEach { (litteral, attendu) ->
                assertEquals(litteral, attendu, Empreinte.ecrireNombre(litteral, flottants = false))
            }
    }

    /**
     * Sur la JVM des tests (Java 21), `Float.toString` et `Double.toString` donnent la plus
     * courte écriture : notre calcul, qui n'en dépend pas (le téléphone a sa propre
     * bibliothèque), doit tomber d'accord avec eux.
     */
    @Test
    fun `plus courte ecriture identique a celle de Java 21`() {
        fun normalise(s: String) = BigDecimal(s).stripTrailingZeros().toPlainString()
        val hasard = Random(36)
        repeat(20_000) {
            val f = Float.fromBits(hasard.nextInt())
            if (f.isFinite() && f != 0f) {
                assertEquals("float ${f.toRawBits()}", normalise(f.toString()), Empreinte.plusCourt(f))
            }
            val d = Double.fromBits(hasard.nextLong())
            if (d.isFinite() && d != 0.0) {
                assertEquals("double ${d.toRawBits()}", normalise(d.toString()), Empreinte.plusCourt(d))
            }
        }
        for (k in 1..2_000) {
            val f = k / 1000f
            assertEquals("$k/1000", normalise(f.toString()), Empreinte.plusCourt(f))
        }
    }

    @Test
    fun `deux mille elements en moins d une demi seconde`() {
        val elements = List(2_000) { i ->
            Item(
                id = "note-$i", parentId = "dossier-${i % 20}", title = "Note inventée n° $i",
                updatedAt = 1_765_000_000_000L + i,
                blocks = List(5) { b -> Block(id = "b$i-$b", text = "Paragraphe $b de la note $i, avec é et 😀.") }
            )
        }
        elements.take(100).forEach { Empreinte.de(it) } // chauffe
        val debut = System.nanoTime()
        val empreintes = elements.map { Empreinte.de(it) }
        val duree = (System.nanoTime() - debut) / 1_000_000
        println("EmpreinteTest : 2 000 éléments en $duree ms (JVM des tests)")
        assertEquals(2_000, empreintes.toSet().size)
        assertTrue("2 000 empreintes en $duree ms", duree < 500)
    }
}
