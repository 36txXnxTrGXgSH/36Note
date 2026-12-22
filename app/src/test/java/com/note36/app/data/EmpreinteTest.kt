package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import java.math.BigDecimal
import java.math.MathContext
import java.math.RoundingMode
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
        assertEquals(33, cas.size)
        val parNom = mutableMapOf<String, String>()
        var parItem = 0
        var parArbre = 0
        var parInconnus = 0
        for (c in cas) {
            val nom = c.texte("nom")
            val entree = c.texte("entreeTexte")
            val forme = c.texte("formeCanonique")
            val empreinte = c.texte("empreinte")
            assertEquals("SHA-256 du cas $nom", empreinte, Empreinte.sha256(forme))

            // Le chemin réel du téléphone : l'élément relu comme 36note.json, puis canonisé — champs
            // inconnus compris, gardés par l'Item depuis FR-089. Une valeur d'énumération inconnue
            // (type « CARTE ») ne se relit pas : seul l'arbre la canonise.
            val inconnus = c.getValue("champsInconnus").jsonPrimitive.boolean
            val item = try {
                lecteur.decodeFromString(Item.serializer(), entree)
            } catch (e: kotlinx.serialization.SerializationException) {
                assertTrue("cas $nom : ${e.message}", inconnus && e.message.orEmpty().contains("does not contain element"))
                null
            }
            if (item != null) {
                assertEquals("forme canonique du cas $nom", forme, Empreinte.formeCanonique(item))
                assertEquals("empreinte du cas $nom", empreinte, Empreinte.de(item))
                parItem++
                if (inconnus) parInconnus++
            }
            if (c.getValue("entreeComplete").jsonPrimitive.boolean) {
                // Même résultat sur l'arbre JSON lui-même.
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
        assertEquals(30 + parInconnus, parItem)
        assertTrue("au moins un cas à champs inconnus relu par l'Item", parInconnus >= 1)
        assertTrue(parArbre >= 3)
    }

    /**
     * Vecteur `images-de-cellule` (D-064) : le téléphone recalcule lui-même `imageIds` — à chaque
     * écriture (`NoteAccess`), au partage entrant — : il doit trouver la liste du PC, dans le même
     * ordre (celui de la note : les cellules du tableau, « 10:0 » après « 2:1 », puis l'image du
     * bloc suivant), sans quoi l'empreinte de synchronisation diffère d'un côté à l'autre.
     */
    @Test
    fun `images de cellule, meme imageIds, memes octets et meme empreinte que le PC`() {
        val c = vecteurs().single { it.texte("nom") == "images-de-cellule" }
        val item = lecteur.decodeFromString(Item.serializer(), c.texte("entreeTexte"))
        assertEquals(
            listOf("img-2-1-a", "img-2-1-b", "img-10-0", "img-bloc"),
            idsDesImages(item.blocks)
        )
        assertEquals(item.imageIds, idsDesImages(item.blocks))
        // La note telle que le téléphone la recalcule : liste reconstruite, même forme, même empreinte.
        val recalculee = item.copy(imageIds = idsDesImages(item.blocks))
        assertEquals(c.texte("formeCanonique"), Empreinte.formeCanonique(recalculee))
        assertEquals(c.texte("empreinte"), Empreinte.de(recalculee))
        // Réécrite par le téléphone puis relue : rien ne bouge.
        val relue = lecteur.decodeFromString(Item.serializer(), Empreinte.json.encodeToString(Item.serializer(), recalculee))
        assertEquals(c.texte("empreinte"), Empreinte.de(relue))
        // Le PC réécrit les clés de cellImages triées, le téléphone dans l'ordre où il les tient :
        // les octets du fichier peuvent différer, ni imageIds ni l'empreinte.
        val table = recalculee.blocks.first().table!!
        val inverse = recalculee.copy(blocks = listOf(recalculee.blocks.first().copy(
            table = table.copy(cellImages = LinkedHashMap(table.cellImages.entries.reversed().associate { it.key to it.value }))
        )) + recalculee.blocks.drop(1))
        assertEquals(listOf("2:1", "10:0"), inverse.blocks.first().table!!.cellImages.keys.toList())
        assertNotEquals(
            Empreinte.json.encodeToString(Item.serializer(), recalculee),
            Empreinte.json.encodeToString(Item.serializer(), inverse)
        )
        assertEquals(recalculee.imageIds, idsDesImages(inverse.blocks))
        assertEquals(c.texte("empreinte"), Empreinte.de(inverse))
    }

    @Test
    fun `empreinte de liste identique a Windows (D-032)`() {
        val liste = mapOf("b-2" to "f".repeat(64), "a" to "1".repeat(64))
        assertEquals("b315bc33b6ea7ef04deb3eafe545018581e9defeabd88ac3cc5e7613d48698e0", Empreinte.deListe(liste))
        assertEquals("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", Empreinte.deListe(emptyMap()))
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

    /** D-023 : mêmes valeurs que le test `ecrire_f32_selon_d023` du dépôt Windows. */
    @Test
    fun `flottants quelconques selon D-023`() {
        mapOf(
            0x3F0973B4 to "0.53692174", // six écritures de 8 chiffres se relisent : la plus proche
            0x3F10D463 to "0.56574076", // 611 / 1080
            0x3F56FE1B to "0.83981484", // 907 / 1080
            0x3F071111 to "0.52760416", // 1013 / 1920
            0x3E880F2C to "0.26574075", // 287 / 1080
            0x3DCCCCD3 to "0.100000046", // 9 chiffres significatifs
            0x3EB10000 to "0.34570312", // 0.345703125 exactement : égalité, chiffre pair
            0x3E020000 to "0.12695312", // 0.126953125 exactement
            0x3D040000 to "0.032226562", // 0.0322265625 exactement
            0x00000001 to "0.000000000000000000000000000000000000000000001",
            0x7F7FFFFF to "340282350000000000000000000000000000000",
            0xBF0973B4.toInt() to "-0.53692174",
        ).forEach { (bits, attendu) ->
            assertEquals("0x${Integer.toHexString(bits)}", attendu, Empreinte.plusCourt(Float.fromBits(bits)))
        }
        assertEquals("0.56574076", Empreinte.plusCourt(611f / 1080f))
        // Littéraux d'entrée des vecteurs : une autre écriture que la canonique.
        mapOf("0.53692171" to "0.53692174", "0.83981482" to "0.83981484", "0.52760418" to "0.52760416",
            "0.26574076" to "0.26574075", "0.345703125" to "0.34570312")
            .forEach { (litteral, attendu) ->
                assertEquals(litteral, attendu, Empreinte.ecrireNombre(litteral, flottants = true))
            }
        mapOf("0.30000000000000003" to "0.30000000000000004", "0.38461538461538461" to "0.38461538461538464",
            "0.14285714285714284" to "0.14285714285714285", "1125899906842624.25" to "1125899906842624.2",
            "1125899906842624.75" to "1125899906842624.8", "-2.5" to "-2.5")
            .forEach { (litteral, attendu) ->
                assertEquals(litteral, attendu, Empreinte.ecrireNombre(litteral, flottants = false))
            }
        assertEquals("0." + "0".repeat(323) + "5", Empreinte.plusCourt(Double.fromBits(1L)))
    }

    /**
     * La relecture exacte (milieux entre voisins) de [Empreinte.plusCourt] doit donner le même
     * résultat que D-023 appliquée avec la lecture de la JVM des tests (Java 21, correctement
     * arrondie) : premier n dont l'arrondi HALF_EVEN de la valeur exacte se relit par `toFloat`.
     */
    @Test
    fun `relecture exacte identique a la lecture de Java 21`() {
        fun d023(exact: BigDecimal, max: Int, relue: (String) -> Boolean): String {
            for (n in 1..max) {
                val texte = exact.round(MathContext(n, RoundingMode.HALF_EVEN)).stripTrailingZeros().toPlainString()
                if (relue(texte)) return texte
            }
            error("aucune écriture")
        }
        val hasard = Random(36)
        repeat(20_000) {
            val f = Float.fromBits(hasard.nextInt())
            if (f.isFinite() && f != 0f) {
                val attendu = d023(BigDecimal(f.toDouble()), 9) { it.toFloat() == f }
                assertEquals("float ${f.toRawBits()}", attendu, Empreinte.plusCourt(f))
            }
            val d = Double.fromBits(hasard.nextLong())
            if (d.isFinite() && d != 0.0) {
                val attendu = d023(BigDecimal(d), 17) { it.toDouble() == d }
                assertEquals("double ${d.toRawBits()}", attendu, Empreinte.plusCourt(d))
            }
        }
        for (k in 1..2_000) {
            val f = k / 1000f
            assertEquals("$k/1000", d023(BigDecimal(f.toDouble()), 9) { it.toFloat() == f }, Empreinte.plusCourt(f))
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
