package com.note36.app.data

import java.math.BigDecimal
import java.math.BigInteger
import java.math.MathContext
import java.math.RoundingMode
import java.security.MessageDigest
import kotlin.math.abs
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
 *   même valeur (`Float` pour `scale` et `largeurTelephone` d'une image — celle d'un bloc ou celles
 *   des cellules d'un tableau, `table.cellImages` (D-064) —, seuls champs `Float` du modèle ;
 *   `Double` pour tout autre nombre, champs inconnus compris), sans exposant,
 *   sans zéro final ni point final, `-0` écrit `0`.
 * - les champs inconnus gardés par l'élément (FR-089) en font partie, comme sur le PC.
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
        return StringBuilder().also { ecrire(sansOuverture, it, Niveau.ITEM) }.toString()
    }

    /**
     * Forme canonique d'un arbre JSON quelconque, dont les nombres à virgule sont des `Double`.
     * Sert aux éléments venus d'une version plus récente (champs que [Item] ne connaît pas).
     */
    fun formeCanonique(element: JsonElement): String =
        StringBuilder().also { ecrire(element, it, Niveau.AUTRE) }.toString()

    /**
     * Empreinte d'une liste d'éléments (décision D-032, même calcul que `synchro::empreinte_liste`
     * côté Windows) : SHA-256 de `<id>:<empreinte>\n` pour chaque élément, par identifiant
     * croissant. Les identifiants sont en ASCII : l'ordre des `String` est celui des octets.
     */
    fun deListe(empreintes: Map<String, String>): String =
        sha256(empreintes.toSortedMap().entries.joinToString("") { (id, valeur) -> "$id:$valeur\n" })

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
     * Où l'on est dans l'arbre d'un [Item] encodé : seuls `scale` et `largeurTelephone` d'une
     * image (celle d'un bloc, ou une image de cellule : `table.cellImages.<clé>[i]`, D-064) sont
     * des `Float` ; tout autre nombre à virgule (champ inconnu compris) est un `Double` — la même
     * règle que `note36-core::empreinte`, où ces champs sont typés `f32` dans les deux cas.
     */
    private enum class Niveau { ITEM, BLOCS, BLOC, TABLE, CELLULES, IMAGES, IMAGE, FLOTTANT, AUTRE }

    private fun niveauDe(parent: Niveau, cle: String): Niveau = when {
        parent == Niveau.ITEM && cle == "blocks" -> Niveau.BLOCS
        parent == Niveau.BLOC && cle == "image" -> Niveau.IMAGE
        parent == Niveau.BLOC && cle == "table" -> Niveau.TABLE
        parent == Niveau.TABLE && cle == "cellImages" -> Niveau.CELLULES
        parent == Niveau.CELLULES -> Niveau.IMAGES
        parent == Niveau.IMAGE && (cle == "scale" || cle == "largeurTelephone") -> Niveau.FLOTTANT
        else -> Niveau.AUTRE
    }

    private fun ecrire(element: JsonElement, sortie: StringBuilder, niveau: Niveau) {
        when (element) {
            is JsonNull -> sortie.append("null")
            is JsonPrimitive -> when {
                element.isString -> ecrireChaine(element.content, sortie)
                element.content == "true" || element.content == "false" -> sortie.append(element.content)
                else -> sortie.append(ecrireNombre(element.content, flottants = niveau == Niveau.FLOTTANT))
            }
            is JsonArray -> {
                val enfant = when (niveau) {
                    Niveau.BLOCS -> Niveau.BLOC
                    Niveau.IMAGES -> Niveau.IMAGE
                    else -> Niveau.AUTRE
                }
                sortie.append('[')
                element.forEachIndexed { indice, valeur ->
                    if (indice > 0) sortie.append(',')
                    ecrire(valeur, sortie, enfant)
                }
                sortie.append(']')
            }
            is JsonObject -> {
                sortie.append('{')
                element.keys.sortedWith(ParPointsDeCode).forEachIndexed { indice, cle ->
                    if (indice > 0) sortie.append(',')
                    ecrireChaine(cle, sortie)
                    sortie.append(':')
                    ecrire(element.getValue(cle), sortie, niveauDe(niveau, cle))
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
     * Écriture canonique d'un `Float` (D-023 du dépôt Windows) : pour n = 1 à 9, la valeur binaire
     * **exacte** arrondie à n chiffres significatifs au plus proche, égalité au pair (HALF_EVEN) ;
     * on retient le premier n dont le décimal se relit en le même `Float`. Écrite sans exposant,
     * sans zéro final ni point final ; `-0` donne `0`, une valeur non finie `null`.
     *
     * Jamais `Float.toString()` : son écriture n'est garantie ni la plus courte (avant Java 19,
     * et la bibliothèque du téléphone est la sienne) ni, à longueur égale, la même que celle du
     * PC — plusieurs écritures de longueur minimale se relisent souvent en la même valeur.
     */
    fun plusCourt(valeur: Float): String {
        if (!valeur.isFinite()) return "null"
        if (valeur == 0f) return "0"
        val a = abs(valeur)
        val bas = BigDecimal(Math.nextDown(a).toDouble())
        val haut = Math.nextUp(a).takeIf { it.isFinite() }?.let { BigDecimal(it.toDouble()) }
        return canonique(valeur < 0, BigDecimal(a.toDouble()), bas, haut, a.toRawBits() and 1 == 0, 9)
    }

    /** Comme [plusCourt] pour un `Double` (n de 1 à 17). */
    fun plusCourt(valeur: Double): String {
        if (!valeur.isFinite()) return "null"
        if (valeur == 0.0) return "0"
        val a = abs(valeur)
        val bas = BigDecimal(Math.nextDown(a))
        val haut = Math.nextUp(a).takeIf { it.isFinite() }?.let { BigDecimal(it) }
        return canonique(valeur < 0, BigDecimal(a), bas, haut, a.toRawBits() and 1L == 0L, 17)
    }

    private val DEMI = BigDecimal("0.5")

    /**
     * [exact] : valeur absolue exacte ; [bas] / [haut] : flottants voisins (exacts, [haut] nul
     * après le plus grand fini) ; [pair] : mantisse paire.
     *
     * La relecture est faite en arithmétique exacte plutôt que par `String.toFloat()` : un décimal
     * se relit en la valeur s'il est strictement entre les milieux qui la séparent de ses voisins,
     * ou sur l'un d'eux quand la mantisse est paire (arrondi au pair de la lecture). C'est la
     * définition de la lecture correctement arrondie, sans dépendre de celle du téléphone.
     */
    private fun canonique(
        negatif: Boolean, exact: BigDecimal, bas: BigDecimal, haut: BigDecimal?, pair: Boolean, maxChiffres: Int,
    ): String {
        val borneBas = (exact + bas).multiply(DEMI)
        val borneHaut = if (haut != null) (exact + haut).multiply(DEMI) else exact + (exact - bas).multiply(DEMI)
        for (n in 1..maxChiffres) {
            val arrondi = exact.round(MathContext(n, RoundingMode.HALF_EVEN))
            val dessous = arrondi.compareTo(borneBas)
            val dessus = arrondi.compareTo(borneHaut)
            val relue = (dessous > 0 && dessus < 0) || (pair && (dessous == 0 || dessus == 0))
            if (relue) {
                val texte = arrondi.stripTrailingZeros().toPlainString()
                return if (negatif) "-$texte" else texte
            }
        }
        // Inatteignable : 9 (Float) ou 17 (Double) chiffres se relisent toujours.
        val texte = exact.round(MathContext(maxChiffres, RoundingMode.HALF_EVEN)).stripTrailingZeros().toPlainString()
        return if (negatif) "-$texte" else texte
    }
}
