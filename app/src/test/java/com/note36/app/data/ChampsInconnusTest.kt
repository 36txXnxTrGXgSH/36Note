package com.note36.app.data

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Champs JSON inconnus gardés et réécrits tels quels (FR-089) : un `36note.json` écrit par une
 * version plus récente (téléphone ou PC) survit à une modification et à une réécriture.
 */
class ChampsInconnusTest {

    /** Même réglage que `NotesRepository.json`. */
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        prettyPrint = false
    }

    private val futur = """{"version":3,"liste":[1,"deux",null],"objet":{"a":0.1}}"""

    /** Un document avec `champFutur` sur chaque structure. */
    private val document = """
        {"app":"36Note","version":1,"exportedAt":0,"items":[
          {"id":"dossier","type":"FOLDER","title":"Coffre","champFutur":$futur,
           "lock":{"salt":"c2Vs","check":"Y2hr","iterations":120000,"champFutur":"verrou"},
           "lockOwnerId":"dossier"},
          {"id":"n1","parentId":null,"title":"Note","champFutur":42,"autreFutur":true,
           "blocks":[
             {"id":"b1","type":"TEXT","text":"Bonjour","champFutur":"bloc",
              "spans":[{"start":0,"end":3,"bold":true,"champFutur":[1,2]}]},
             {"id":"b2","type":"TABLE","table":{"rows":[["a","b"]],"headerRow":false,"champFutur":{"x":1},
              "cellSpans":{"0:0":[{"start":0,"end":1,"italic":true,"champFutur":"cellule"}]}}},
             {"id":"b3","type":"IMAGE","image":{"id":"i1","key":"a2V5","scale":0.30000001192092896,
              "champFutur":0.30000001192092896}}
           ]}
        ]}
    """.trimIndent()

    /** Le chemin de `NotesRepository` : flux strict, puis l'arbre s'il y a des clés inconnues. */
    private fun relire(texte: String) = json.lireAvecInconnus(Note36Document.serializer(), texte)

    private fun ecrire(doc: Note36Document) = json.encodeToString(Note36Document.serializer(), doc)

    private fun JsonElement.objet(vararg chemin: Any): JsonObject {
        var courant: JsonElement = this
        for (pas in chemin) {
            courant = when (pas) {
                is Int -> courant.jsonArray[pas]
                else -> courant.jsonObject.getValue(pas as String)
            }
        }
        return courant.jsonObject
    }

    @Test
    fun `chaque structure garde ses champs inconnus apres modification et reecriture`() {
        val doc = relire(document)
        val note = doc.items[1]
        assertEquals("42", note.inconnus.getValue("champFutur").jsonPrimitive.content)
        // Une modification par Android : titre et texte d'un bloc changés, par copy.
        val modifiee = note.copy(
            title = "Note modifiée",
            blocks = note.blocks.mapIndexed { i, b -> if (i == 0) b.copy(text = "Bonsoir") else b },
        )
        val texte = ecrire(doc.copy(items = listOf(doc.items[0], modifiee)))
        val arbre = Json.parseToJsonElement(texte)

        val dossier = arbre.objet("items", 0)
        assertEquals(Json.parseToJsonElement(futur), dossier.getValue("champFutur"))
        assertEquals("verrou", arbre.objet("items", 0, "lock").getValue("champFutur").jsonPrimitive.content)
        val n1 = arbre.objet("items", 1)
        assertEquals("Note modifiée", n1.getValue("title").jsonPrimitive.content)
        assertEquals("42", n1.getValue("champFutur").jsonPrimitive.content)
        assertEquals("true", n1.getValue("autreFutur").jsonPrimitive.content)
        assertEquals("Bonsoir", arbre.objet("items", 1, "blocks", 0).getValue("text").jsonPrimitive.content)
        assertEquals("bloc", arbre.objet("items", 1, "blocks", 0).getValue("champFutur").jsonPrimitive.content)
        assertEquals(
            Json.parseToJsonElement("[1,2]"),
            arbre.objet("items", 1, "blocks", 0, "spans", 0).getValue("champFutur"),
        )
        assertEquals(
            Json.parseToJsonElement("""{"x":1}"""),
            arbre.objet("items", 1, "blocks", 1, "table").getValue("champFutur"),
        )
        val cellule = arbre.objet("items", 1, "blocks", 1, "table", "cellSpans")
            .getValue("0:0").jsonArray[0].jsonObject
        assertEquals("cellule", cellule.getValue("champFutur").jsonPrimitive.content)
        assertEquals(
            "0.30000001192092896",
            arbre.objet("items", 1, "blocks", 2, "image").getValue("champFutur").jsonPrimitive.content,
        )

        // Relu puis réécrit encore : identique (rien ne se perd ni ne s'ajoute au fil des écritures).
        assertEquals(texte, ecrire(relire(texte)))
        // Les champs connus restent lus normalement.
        assertTrue(relire(texte).items[1].blocks[0].spans[0].bold)
    }

    @Test
    fun `chemin rapide et chemin par l arbre donnent le meme document`() {
        // Avec des clés inconnues : la lecture stricte échoue, l'arbre les garde.
        val parArbre = json.decodeFromString(Note36Document.serializer(), document)
        assertEquals(parArbre, relire(document))
        // Sans clé inconnue : lu en flux, même résultat que par l'arbre.
        val sans = ecrire(Note36Document(items = listOf(Item(id = "n", title = "t",
            blocks = listOf(Block(id = "b", text = "x", spans = listOf(StyleSpan(0, 1, bold = true))))))))
        assertEquals(json.decodeFromString(Note36Document.serializer(), sans), relire(sans))
    }

    @Test
    fun `sans champ inconnu l ecriture est inchangee`() {
        val item = Item(id = "n", title = "t", blocks = listOf(Block(id = "b", text = "x")))
        val texte = json.encodeToString(Item.serializer(), item)
        assertTrue(!texte.contains("inconnus"))
        assertEquals(item, json.decodeFromString(Item.serializer(), texte))
        assertEquals(AUCUN_INCONNU, json.decodeFromString(Item.serializer(), texte).inconnus)
    }

    @Test
    fun `l empreinte compte les champs inconnus comme le PC`() {
        val note = relire(document).items[1]
        val forme = Empreinte.formeCanonique(note)
        // Champ inconnu : Double ; scale, champ Float du modèle : Float (D-023).
        assertTrue(forme, forme.contains("\"champFutur\":0.30000001192092896"))
        assertTrue(forme, forme.contains("\"scale\":0.3,"))
        assertTrue(forme, forme.contains("\"autreFutur\":true"))
        // Même forme que l'arbre JSON complet de l'élément (le chemin du PC).
        val arbre = json.encodeToJsonElement(Item.serializer(), note).jsonObject
        val attendu = Empreinte.formeCanonique(JsonObject(arbre - Empreinte.CHAMP_IGNORE))
            .replace("\"scale\":0.30000001192092896", "\"scale\":0.3")
        assertEquals(attendu, forme)
        // Un champ inconnu changé de l'autre côté change l'empreinte.
        val autre = note.copy(inconnus = JsonObject(note.inconnus + ("champFutur" to Json.parseToJsonElement("43"))))
        assertTrue(Empreinte.de(autre) != Empreinte.de(note))
    }

    /**
     * Mesure (FR-089) : lecture et écriture d'un `36note.json` de 2 000 notes, **avant et après
     * dans le même lancement de la JVM**, en alternance.
     *
     * « Avant » : les modèles de 837c3b4 ([com.note36.app.data.avantfr089]), lus comme alors par
     * `decodeFromString` (`ignoreUnknownKeys`). « Après » : les modèles actuels par
     * `lireAvecInconnus`, le chemin de `NotesRepository`. Mesurés seuls, chacun dans sa JVM, les
     * temps variaient trop d'un lancement à l'autre pour conclure (revue de FR-089) : ici les deux
     * voient le même état de la machine, le même JIT et le même ramasse-miettes, et l'ordre
     * s'inverse à chaque tour pour qu'aucun ne profite d'être second.
     *
     * Ne vérifie que l'identité des deux écritures ; les temps sont écrits sur la sortie (`MESURE`).
     */
    @Test
    fun `mesure lecture et ecriture de 2000 notes avant et apres`() {
        val items = (0 until 2000).map { n ->
            Item(
                id = "note-$n",
                title = "Note $n",
                createdAt = 1_700_000_000_000 + n,
                updatedAt = 1_700_000_000_000 + n,
                blocks = (0 until 10).map { b ->
                    Block(
                        id = "b-$n-$b",
                        type = if (b % 3 == 0) BlockType.BULLET else BlockType.TEXT,
                        text = "Ligne $b de la note $n, avec un peu de texte pour faire bonne mesure.",
                        spans = listOf(StyleSpan(start = 0, end = 5, bold = true)),
                    )
                },
            )
        }
        val texte = ecrire(Note36Document(items = items))
        val avantSerialiseur = com.note36.app.data.avantfr089.Note36Document.serializer()
        val lireAvant = { json.decodeFromString(avantSerialiseur, texte) }
        val lireApres = { relire(texte) }
        val docAvant = lireAvant()
        val docApres = lireApres()
        // Même document des deux côtés : les deux écritures sont identiques à l'octet.
        assertEquals(texte, json.encodeToString(avantSerialiseur, docAvant))
        assertEquals(texte, ecrire(docApres))
        val ecrireAvant = { json.encodeToString(avantSerialiseur, docAvant) }
        val ecrireApres = { ecrire(docApres) }

        fun chrono(bloc: () -> Any): Long {
            val debut = System.nanoTime()
            bloc()
            return System.nanoTime() - debut
        }
        val operations = listOf(lireAvant, lireApres, ecrireAvant, ecrireApres)
        repeat(TOURS_CHAUFFE) { operations.forEach { chrono(it) } }
        val temps = List(operations.size) { mutableListOf<Long>() }
        repeat(TOURS_MESURE) { tour ->
            // Lecture puis écriture ; avant/après, puis après/avant au tour suivant.
            for (paire in listOf(0, 2)) {
                val ordre = if (tour % 2 == 0) listOf(paire, paire + 1) else listOf(paire + 1, paire)
                ordre.forEach { k -> temps[k] += chrono(operations[k]) }
            }
        }
        fun mediane(k: Int) = temps[k].sorted()[temps[k].size / 2] / 1_000_000.0
        fun ecart(apres: Int, avant: Int) = (mediane(apres) / mediane(avant) - 1) * 100
        println(
            "MESURE FR-089 : 2000 notes, ${texte.length / 1024} Kio, $TOURS_MESURE tours alternés " +
                "(médianes) — lecture avant %.1f ms, après %.1f ms (%+.1f %%) ; écriture avant %.1f ms, après %.1f ms (%+.1f %%)"
                    .format(mediane(0), mediane(1), ecart(1, 0), mediane(2), mediane(3), ecart(3, 2))
        )
        assertEquals(2000, docApres.items.size)
    }

    private companion object {
        const val TOURS_CHAUFFE = 10
        const val TOURS_MESURE = 40
    }
}
