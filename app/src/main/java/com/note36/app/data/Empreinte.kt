package com.note36.app.data

import java.math.BigDecimal
import java.math.BigInteger
import java.math.MathContext
import java.math.RoundingMode
import java.security.MessageDigest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/**
 * Empreinte canonique d'un élément : SHA-256, en hexadécimal minuscule, de son JSON canonique
 * sans `openedAt`.
 *
 * Sert à la synchronisation avec 36Note pour Windows, qui décide **par contenu, jamais par
 * date** : le pont annonce l'empreinte de chaque élément et le PC n'échange que ce qui a changé.
 * Le PC calcule exactement la même (`note36-core::empreinte`) ; la règle est écrite au caractère
 * près dans `docs/ARCHITECTURE.md` du dépôt Windows (section « Empreinte canonique »), et
 * `EmpreinteTest` vérifie les vecteurs produits par Windows (`vecteurs-rust/empreintes.json`).
 *
 * ## La règle
 * - l'élément tel que `36note.json` l'écrit (`encodeDefaults = true`, nulls compris), **sans le
 *   champ `openedAt`** de l'élément (il change à chaque ouverture) ;
 * - aucun espace ; clés triées par **points de code** — pas par [String.compareTo], qui compare
 *   des unités UTF-16 et placerait un émoji avant U+FF61 ;
 * - chaînes : `"` et `\` échappés, `\b \f \n \r \t`, les autres caractères < U+0020 en `\u00xx`
 *   minuscule, tout le reste tel quel (UTF-8) ;
 * - entiers en décimal ; nombres à virgule par la **plus courte écriture** qui se relit en la
 *   même valeur (`Float` pour les champs `Float` du modèle, `Double` sinon), sans exposant, sans
 *   zéro final ni point final, `-0` écrit `0`.
 *
 * Les octets des images n'entrent pas dans l'empreinte : [ImageRef.version] change à chaque
 * rotation et [ImageRef.key] avec le contenu.
 */
object Empreinte {

    /** Champ retiré de la forme canonique. */
    const val CHAMP_IGNORE = "openedAt"

    /** Même réglage que `NotesRepository.json` (vérifié par `EmpreinteTest`). */
    internal val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        prettyPrint = false
    }

    /** Empreinte de [item]. */
    fun de(item: Item): String = sha256(formeCanonique(item))

    /** Forme canonique de [item]. */
    fun formeCanonique(item: Item): String {
        val arbre = json.encodeToJsonElement(Item.serializer(), item)
        val sansOuverture = if (arbre is JsonObject) JsonObject(arbre - CHAMP_IGNORE) else arbre
        return StringBuilder().also { ecrire(sansOuverture, it, flottants = true) }.toString()
    }

    /**
     * Forme canonique d'un arbre JSON quelconque, dont les nombres à virgule sont des `Double`.
     * Sert aux éléments venus d'une version plus récente (champs que [Item] ne connaît pas).
     */
    fun formeCanonique(element: JsonElement): String =
        StringBuilder().also { ecrire(element, it, flottants = false) }.toString()

    /** SHA-256 des octets UTF-8 de [texte], en hexadécimal minuscule. */
    fun sha256(texte: String): String {
        val condensat = MessageDigest.getInstance("SHA-256").digest(texte.toByteArray(Charsets.UTF_8))
        val hexa = StringBuilder(64)
        for (octet in condensat) {
            val valeur = octet.toInt() and 0xff
            hexa.append(CHIFFRES[valeur shr 4]).append(CHIFFRES[valeur and 0x0f])
        }
        return hexa.toString()
    }

    private const val CHIFFRES = "0123456789abcdef"

    // ---------------------------------------------------------------- écriture

    /**
     * [flottants] : l'arbre vient d'un [Item] encodé, dont les seuls nombres à virgule sont des
     * `Float` (`ImageRef.scale`, `ImageRef.largeurTelephone`) ; sinon ce sont des `Double`.
     */
    private fun ecrire(element: JsonElement, sortie: StringBuilder, flottants: Boolean) {
        when (element) {
            is JsonNull -> sortie.append("null")
            is JsonPrimitive -> when {
                element.isString -> ecrireChaine(element.content, sortie)
                element.content == "true" || element.content == "false" -> sortie.append(element.content)
                else -> sortie.append(ecrireNombre(element.content, flottants))
            }
            is JsonArray -> {
                sortie.append('[')
                element.forEachIndexed { indice, valeur ->
                    if (indice > 0) sortie.append(',')
                    ecrire(valeur, sortie, flottants)
                }
                sortie.append(']')
            }
            is JsonObject -> {
                sortie.append('{')
                element.keys.sortedWith(ParPointsDeCode).forEachIndexed { indice, cle ->
                    if (indice > 0) sortie.append(',')
                    ecrireChaine(cle, sortie)
                    sortie.append(':')
                    ecrire(element.getValue(cle), sortie, flottants)
                }
                sortie.append('}')
            }
        }
    }

    /** Ordre des points de code Unicode (équivaut à l'ordre des octets UTF-8). */
    internal object ParPointsDeCode : Comparator<String> {
        override fun compare(a: String, b: String): Int {
            var i = 0
            var j = 0
            while (i < a.length && j < b.length) {
                val ca = a.codePointAt(i)
                val cb = b.codePointAt(j)
                if (ca != cb) return ca.compareTo(cb)
                i += Character.charCount(ca)
                j += Character.charCount(cb)
            }
            return (a.length - i).compareTo(b.length - j)
        }
    }

    private fun ecrireChaine(texte: String, sortie: StringBuilder) {
        sortie.append('"')
        for (c in texte) {
            when {
                c == '"' -> sortie.append("\\\"")
                c == '\\' -> sortie.append("\\\\")
                c == '\b' -> sortie.append("\\b")
                c == '\u000C' -> sortie.append("\\f")
                c == '\n' -> sortie.append("\\n")
                c == '\r' -> sortie.append("\\r")
                c == '\t' -> sortie.append("\\t")
                c < ' ' -> sortie.append("\\u00").append(CHIFFRES[c.code shr 4]).append(CHIFFRES[c.code and 0x0f])
                else -> sortie.append(c)
            }
        }
        sortie.append('"')
    }

    private val ENTIER = Regex("-?[0-9]+")
    private val LONG_MIN = BigInteger.valueOf(Long.MIN_VALUE)
    private val ULONG_MAX = BigInteger("18446744073709551615")

    /**
     * Littéral numérique → écriture canonique. Un entier qui tient en 64 bits (signé ou non) est
     * écrit tel quel ; tout autre nombre est ramené à sa valeur `Float` ([flottants]) ou `Double`
     * la plus proche, puis écrit par [plusCourt].
     */
    internal fun ecrireNombre(litteral: String, flottants: Boolean): String {
        if (ENTIER.matches(litteral)) {
            val entier = BigInteger(litteral)
            if (entier >= LONG_MIN && entier <= ULONG_MAX) return entier.toString()
        }
        return if (flottants) plusCourt(litteral.toFloat()) else plusCourt(litteral.toDouble())
    }

    /**
     * Plus courte écriture décimale qui se relit en le même `Float`, sans exposant, sans zéro
     * final ni point final ; `-0` donne `0`, une valeur non finie `null`.
     *
     * Calculée ici plutôt que par `Float.toString()` : celui-ci écrit `1.0E-5` (à normaliser) et
     * n'est la plus courte écriture garantie que depuis Java 19 — le téléphone a sa propre
     * bibliothèque.
     */
    fun plusCourt(valeur: Float): String {
        if (!valeur.isFinite()) return "null"
        if (valeur == 0f) return "0"
        return plusCourt(BigDecimal(valeur.toDouble()), 9) { it.toFloat() == valeur }
    }

    /** Comme [plusCourt] pour un `Double`. */
    fun plusCourt(valeur: Double): String {
        if (!valeur.isFinite()) return "null"
        if (valeur == 0.0) return "0"
        return plusCourt(BigDecimal(valeur), 17) { it.toDouble() == valeur }
    }

    /**
     * Parmi les écritures à `p` chiffres significatifs (p croissant) qui se relisent en la valeur
     * ([relue], lecture correctement arrondie de `String.toFloat` / `toDouble`), la plus proche de
     * la valeur exacte. Les voisines de l'arrondi sont essayées aussi : près d'une puissance de
     * deux, l'intervalle de relecture n'est pas centré sur la valeur.
     */
    private fun plusCourt(exact: BigDecimal, maxChiffres: Int, relue: (String) -> Boolean): String {
        for (p in 1..maxChiffres) {
            val arrondi = exact.round(MathContext(p, RoundingMode.HALF_EVEN))
            val pas = BigDecimal.ONE.scaleByPowerOfTen(arrondi.precision() - arrondi.scale() - p)
            val candidats = listOf(arrondi, arrondi - pas, arrondi + pas)
                .filter { it.signum() != 0 && it.round(MathContext(p, RoundingMode.HALF_EVEN)).compareTo(it) == 0 }
                .map { it.stripTrailingZeros().toPlainString() }
                .filter(relue)
            if (candidats.isNotEmpty()) {
                return candidats.minWith(compareBy { (BigDecimal(it) - exact).abs() })
            }
        }
        // Inatteignable : 9 (Float) ou 17 (Double) chiffres se relisent toujours.
        return exact.stripTrailingZeros().toPlainString()
    }
}
