package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.exchange.Exporter
import java.io.File
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Vecteurs produits par 36Note pour Windows (fiche FR-004 du dépôt Windows) : ce que le PC
 * chiffre ou écrit doit s'ouvrir sur le téléphone, avec le vrai code de l'application —
 * [Crypto], [NoteAccess], [ImageStore], le lecteur de [NotesRepository] et [Exporter].
 *
 * Les fichiers sont des copies de `tests/vecteurs/rust/` du dépôt Windows, rangées dans
 * `src/test/resources/vecteurs-rust/` ; `origine-android/document.json` est le document
 * d'Android dont Rust est parti. **Tous** les fichiers du dossier sont lus et reconnus à leur
 * contenu : un nouveau vecteur (export, note protégée par le PC…) se vérifie en le recopiant,
 * et un type inconnu fait échouer le test plutôt que d'être ignoré en silence.
 * Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class VecteursRustTest {

    private lateinit var app: Note36App
    private val repoJson get() = app.repository.json
    private val listeBlocs = ListSerializer(Block.serializer())

    /** Vecteurs vérifiés par un autre test. */
    private val verifiesAilleurs = setOf(
        "empreintes.json", // EmpreinteTest (FR-073)
        "styles-d061.json" // StylesD061Test (menu « Styles », D-061)
    )

    @Before
    fun preparer() {
        app = ApplicationProvider.getApplicationContext()
    }

    private fun dossier(): File {
        val url = checkNotNull(javaClass.classLoader?.getResource("vecteurs-rust")) {
            "vecteurs-rust absent des ressources de test"
        }
        return File(url.toURI())
    }

    private fun lire(fichier: File): JsonObject =
        Json.parseToJsonElement(fichier.readText(Charsets.UTF_8).removePrefix("﻿")).jsonObject

    private fun JsonObject.texte(cle: String) = getValue(cle).jsonPrimitive.content
    private fun JsonObject.octets(cle: String) = Crypto.unb64(texte(cle))

    @Test
    fun `tous les vecteurs de Windows s'ouvrent sur le telephone`() {
        val fichiers = dossier().listFiles { f -> f.isFile && f.name.endsWith(".json") }.orEmpty().sortedBy { it.name }
        val verifies = mutableListOf<String>()
        for (fichier in fichiers) {
            if (fichier.name in verifiesAilleurs) continue
            val vecteur = lire(fichier)
            assertEquals("${fichier.name} : format", 1, vecteur.texte("format").toInt())
            assertEquals("${fichier.name} : producteur", "36Note Windows", vecteur.texte("producteur"))
            when {
                "verrous" in vecteur -> verrous(vecteur)
                "contenuFichierImg" in vecteur -> image(vecteur)
                "blocsEnClairTexte" in vecteur -> noteProtegee(vecteur)
                "note36Texte" in vecteur -> document(fichier.name, vecteur)
                "cas" in vecteur -> chiffrement(vecteur)
                else -> throw AssertionError("${fichier.name} : type de vecteur inconnu, à traiter dans ce test")
            }
            verifies += fichier.name
        }
        // Les cinq vecteurs de FR-003 sont au moins là.
        assertTrue(
            "vecteurs vérifiés : $verifies",
            verifies.containsAll(listOf("chiffrement.json", "verrou.json", "note-protegee.json", "image.json", "document.json"))
        )
    }

    /** `Crypto.deriveKey` donne la même clé ; `Crypto.decrypt` le clair attendu. */
    private fun chiffrement(vecteur: JsonObject) {
        val cas = vecteur.getValue("cas").jsonArray.map { it.jsonObject }
        assertEquals(12, cas.size)
        for (c in cas) {
            val nom = c.texte("nom")
            val cle = Crypto.deriveKey(c.texte("motDePasse"), c.octets("sel"), c.texte("iterations").toInt())
            assertArrayEquals("clé dérivée : $nom", c.octets("cleDerivee"), cle.encoded)
            assertArrayEquals("clair : $nom", c.octets("clair"), Crypto.decrypt(cle, c.texte("charge")))
            if ("clairTexte" in c) {
                assertEquals("clair texte : $nom", c.texte("clairTexte"), Crypto.decryptToString(cle, c.texte("charge")))
            }
        }
    }

    /** `Crypto.verify` accepte le bon mot de passe et refuse le mauvais. */
    private fun verrous(vecteur: JsonObject) {
        val verrous = vecteur.getValue("verrous").jsonArray.map { it.jsonObject }
        assertTrue(verrous.isNotEmpty())
        var anciens = 0
        for (v in verrous) {
            val nom = v.texte("nom")
            val verrou = repoJson.decodeFromString(LockInfo.serializer(), v.texte("lockTexte"))
            if (verrou.iterations == Crypto.LEGACY_PBKDF2_ITERATIONS) anciens++
            val cle = Crypto.verify(verrou, v.texte("motDePasse"))
            assertNotNull("bon mot de passe : $nom", cle)
            assertArrayEquals("clé : $nom", v.octets("cleDerivee"), cle!!.encoded)
            assertNull("mauvais mot de passe : $nom", Crypto.verify(verrou, v.texte("mauvaisMotDePasse")))
        }
        assertTrue("un ancien verrou (120 000 itérations, champ absent)", anciens >= 1)
    }

    /** Le contenu chiffré par Rust se décode, par [NoteAccess], en la liste de blocs attendue. */
    private fun noteProtegee(vecteur: JsonObject) {
        val item = repoJson.decodeFromString(Item.serializer(), vecteur.texte("itemTexte"))
        assertTrue(item.isProtected)
        assertTrue(item.blocks.isEmpty())
        val attendus = repoJson.decodeFromString(listeBlocs, vecteur.texte("blocsEnClairTexte"))
        val cle = checkNotNull(Crypto.verify(checkNotNull(item.lock), vecteur.texte("motDePasse"))) {
            "le mot de passe de la note protégée par Rust est refusé"
        }
        assertArrayEquals(vecteur.octets("cleDerivee"), cle.encoded)

        val acces = NoteAccess(app.repository)
        assertNull("fermée : illisible", acces.blocksOf(item))
        acces.open(checkNotNull(item.lockOwnerId), cle)
        assertEquals(attendus, acces.blocksOf(item))
        // Et directement, comme NoteAccess le fait.
        assertEquals(attendus, repoJson.decodeFromString(listeBlocs, Crypto.decryptToString(cle, item.encrypted!!)))
    }

    /** Le fichier `.img` écrit par Rust redonne, par [ImageStore], les octets du PNG. */
    private fun image(vecteur: JsonObject) {
        val reference = repoJson.decodeFromString(ImageRef.serializer(), vecteur.texte("imageRefTexte"))
        assertEquals("${reference.id}.img", vecteur.texte("nomFichier"))
        val png = vecteur.octets("png")
        val contenu = vecteur.texte("contenuFichierImg")
        assertArrayEquals(png, Crypto.decrypt(Crypto.keyFromBytes(Crypto.unb64(reference.key)), contenu))

        val fichier = ImageStore.fichier(app, reference.id)
        fichier.parentFile?.mkdirs()
        fichier.writeText(contenu)
        assertArrayEquals(png, ImageStore.lire(app, reference))
    }

    /** [element] sans la clé [cle], à toute profondeur. */
    private fun sans(element: JsonElement, cle: String): JsonElement = when (element) {
        is JsonObject -> JsonObject(element.filterKeys { it != cle }.mapValues { sans(it.value, cle) })
        is JsonArray -> JsonArray(element.map { sans(it, cle) })
        else -> element
    }

    /**
     * Le `.36note` réécrit par Rust (champs inconnus compris) se relit par le lecteur de
     * [NotesRepository] (`36note.json`) et par [Exporter] ; ses éléments sont ceux du document
     * d'Android d'origine, et le coffre s'ouvre avec son mot de passe.
     */
    private fun document(nom: String, vecteur: JsonObject) {
        val texte = vecteur.texte("note36Texte")

        // Comme le fichier de stockage du téléphone : NotesRepository.readItems.
        File(app.filesDir, "36note.json").writeText(texte)
        val lus = NotesRepository.readItems(app)
        assertTrue("$nom : éléments relus", lus.isNotEmpty())

        // Comme un import : Exporter.parseNote36 (identifiants renumérotés).
        val importes = Exporter.parseNote36(texte, null)
        assertEquals(lus.map { it.title }, importes.map { it.title })
        assertEquals(lus.map { it.blocks.size }, importes.map { it.blocks.size })

        if (nom == "document.json") {
            val origine = lire(File(dossier(), "origine-android/document.json"))
            val elementsAndroid = repoJson.decodeFromString(Note36Document.serializer(), origine.texte("note36Texte")).items
            // Les champs que le PC ajoute (`champFuturPc`, inconnus d'Android) sont gardés depuis
            // FR-089 ; hors d'eux, ce sont exactement les éléments d'Android.
            val listeItems = ListSerializer(Item.serializer())
            val arbre = repoJson.encodeToJsonElement(listeItems, lus)
            val ou = Regex("\"ou\":\"(\\w+)\"").findAll(arbre.toString()).map { it.groupValues[1] }.toSet()
            assertTrue("champs inconnus du PC gardés : $ou", ou.containsAll(listOf("item", "lock", "bloc")))
            val sansInconnus = repoJson.decodeFromJsonElement(listeItems, sans(arbre, "champFuturPc"))
            assertEquals("les éléments réécrits par Rust sont ceux d'Android", elementsAndroid, sansInconnus)
        }

        // Le coffre s'ouvre, et la note chiffrée donne les blocs attendus.
        val motsDePasse = vecteur.getValue("motsDePasse").jsonObject
        val enClair = vecteur.getValue("blocsEnClair").jsonObject
        val acces = NoteAccess(app.repository)
        for ((porteur, motDePasse) in motsDePasse) {
            val coffre = lus.first { it.id == porteur }
            acces.open(porteur, checkNotNull(Crypto.verify(checkNotNull(coffre.lock), motDePasse.jsonPrimitive.content)))
        }
        for ((id, blocs) in enClair) {
            val note = lus.first { it.id == id }
            assertEquals("$nom : $id", repoJson.decodeFromJsonElement(listeBlocs, blocs), acces.blocksOf(note))
        }
    }
}
