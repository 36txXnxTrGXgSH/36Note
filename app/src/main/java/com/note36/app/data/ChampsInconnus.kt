package com.note36.app.data

import java.util.concurrent.ConcurrentHashMap
import kotlinx.serialization.DeserializationStrategy
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

/**
 * Champs JSON inconnus gardés tels quels (FR-089).
 *
 * `Item`, `Block`, `StyleSpan`, `TableData`, `ImageRef` et `LockInfo` portent un champ
 * `inconnus`, hors de leur sérialiseur généré (`@Transient`) : les clés qu'une version plus
 * récente de 36Note (téléphone ou PC) a écrites et que celle-ci ne connaît pas. Elles sont
 * relues, gardées par `copy`, et réécrites telles quelles — sans quoi un appareil plus ancien les
 * effacerait à la première modification, et l'empreinte de synchronisation (qui les compte,
 * comme le PC) changerait d'un côté seulement.
 *
 * Une clé connue l'emporte toujours sur une clé inconnue du même nom (aucune ne peut l'être :
 * les inconnues sont justement celles que le sérialiseur généré ne déclare pas).
 */
val AUCUN_INCONNU = JsonObject(emptyMap())

/**
 * Sérialiseur d'une classe à champs inconnus : le sérialiseur généré ([genere], gardé par
 * `@KeepGeneratedSerializer`) pour les champs connus, le reste dans `inconnus`.
 *
 * Hors JSON (aucun autre format n'est employé), il délègue simplement au sérialiseur généré.
 */
open class AvecInconnus<T>(
    private val genere: KSerializer<T>,
    private val lire: (T) -> JsonObject,
    private val avec: (T, JsonObject) -> T,
) : KSerializer<T> {

    override val descriptor: SerialDescriptor get() = genere.descriptor

    private val connus: Set<String> by lazy {
        (0 until genere.descriptor.elementsCount).mapTo(HashSet()) { genere.descriptor.getElementName(it) }
    }

    override fun deserialize(decoder: Decoder): T {
        val entree = decoder as? JsonDecoder ?: return genere.deserialize(decoder)
        // Lecture stricte ([lireAvecInconnus], chemin rapide) : une clé inconnue arrête la lecture
        // et la fait reprendre par l'arbre ; ici, aucune ne peut se perdre.
        if (!entree.json.configuration.ignoreUnknownKeys) return genere.deserialize(decoder)
        val objet = entree.decodeJsonElement().jsonObject
        val valeur = entree.json.decodeFromJsonElement(genere, objet)
        // Chemin courant : aucune clé inconnue, aucune copie.
        if (objet.keys.all { it in connus }) return valeur
        return avec(valeur, JsonObject(objet.filterKeys { it !in connus }))
    }

    override fun serialize(encoder: Encoder, value: T) {
        val inconnus = lire(value)
        val sortie = encoder as? JsonEncoder
        if (sortie == null || inconnus.isEmpty()) return genere.serialize(encoder, value)
        val connu = sortie.json.encodeToJsonElement(genere, value).jsonObject
        sortie.encodeJsonElement(JsonObject(connu + inconnus.filterKeys { it !in connu }))
    }
}

private val stricts = ConcurrentHashMap<Json, Json>()

/**
 * Lit [texte] en gardant les champs inconnus, aussi vite qu'avant FR-089 dans le cas courant :
 * d'abord en flux, avec la même configuration mais **stricte** (une clé inconnue est une
 * erreur) ; s'il y en a une, ou toute autre erreur, relecture par l'arbre JSON, qui garde les
 * clés inconnues ([AvecInconnus]). Un fichier vraiment illisible échoue donc deux fois, avec
 * l'erreur de la seconde lecture.
 */
fun <T> Json.lireAvecInconnus(serialiseur: DeserializationStrategy<T>, texte: String): T {
    val strict = stricts.getOrPut(this) { Json(this) { ignoreUnknownKeys = false } }
    return try {
        strict.decodeFromString(serialiseur, texte)
    } catch (e: SerializationException) {
        decodeFromString(serialiseur, texte)
    } catch (e: IllegalArgumentException) {
        decodeFromString(serialiseur, texte)
    }
}
