package com.note36.app.data.exchange

import android.content.Context
import android.util.Log
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.Note36Document
import java.io.OutputStream
import java.io.Reader
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/**
 * Écriture et lecture d'une sauvegarde `.36note` **au fil de l'eau** : les notes en mémoire, les
 * photos une par une.
 *
 * Une sauvegarde contient les photos d'origine ; cinquante d'entre elles pèsent plus que la mémoire
 * qu'Android accorde à une application. Tenue en un seul texte, elle s'enregistrerait peut-être,
 * mais ne se relirait pas sur le téléphone suivant.
 */
object Sauvegarde {

    /** Plus gros fichier relu, le même que 36Note pour Windows : au-delà, on ne l'annonce pas comme bon. */
    const val OCTETS_MAX = 128L * 1024 * 1024

    /** Tout sauf les photos : tenu en mémoire, donc borné bien plus bas. */
    private const val TEXTE_MAX = 32 * 1024 * 1024

    /** Le fichier, ou ses notes seules, dépasse ce que 36Note accepte de lire. */
    class TropGros : IllegalArgumentException("sauvegarde trop grosse")

    private const val IMAGES = "\"images\""

    /** [images] est parcourue une seule fois, chaque contenu étant écrit avant de lire le suivant. */
    fun ecrire(json: Json, flux: OutputStream, items: List<Item>, images: Sequence<Pair<String, String>>) {
        val sansImages = json.encodeToString(
            Note36Document.serializer(),
            Note36Document(exportedAt = System.currentTimeMillis(), items = items)
        )
        // `images` est le dernier champ du document, et un guillemet dans une note est toujours
        // précédé d'une barre oblique : la dernière occurrence est donc bien celle du champ.
        val sortie = flux.bufferedWriter()
        sortie.write(sansImages, 0, sansImages.lastIndexOf(IMAGES))
        sortie.write("$IMAGES: {")
        images.forEachIndexed { rang, (id, contenu) ->
            sortie.write(if (rang == 0) "\n        " else ",\n        ")
            sortie.write(json.encodeToString(id))
            sortie.write(": ")
            sortie.write(json.encodeToString(contenu))
        }
        sortie.write("\n    }\n}")
        sortie.flush()
    }

    /**
     * Le document de [source] **sans** ses images (texte JSON). Chaque image dont l'identifiant est
     * [voulue] est donnée à [recue] ; les autres sont sautées sans être gardées.
     *
     * @throws IllegalArgumentException si ce n'est pas un objet JSON complet ([TropGros] s'il l'est trop).
     */
    fun lire(source: Reader, voulue: (String) -> Boolean = { false }, recue: (String, String) -> Unit = { _, _ -> }): String =
        Balayage(source).document(voulue, recue)

    private class Balayage(private val source: Reader) {
        private val tampon = CharArray(64 * 1024)
        private var lus = 0
        private var place = 0

        private fun voir(): Char {
            if (place == lus) {
                lus = source.read(tampon)
                place = 0
                require(lus > 0) { "sauvegarde incomplète" }
            }
            return tampon[place]
        }

        private fun prendre(): Char = voir().also { place++ }

        private fun attendre(c: Char) = require(suivant() == c) { "sauvegarde illisible" }

        /** Prochain caractère qui n'est ni un blanc ni la marque d'ordre des octets. */
        private fun suivant(): Char {
            while (voir().isWhitespace() || voir() == '\uFEFF') place++
            return prendre()
        }

        /** Fin d'une chaîne dont le guillemet ouvrant est pris ; copiée telle quelle dans [sortie]. */
        private fun chaine(sortie: StringBuilder?) {
            while (true) {
                val c = prendre()
                sortie?.append(c)
                if (c == '"') return
                if (c == '\\') prendre().let { sortie?.append(it) }
            }
        }

        private fun texteDe(brut: String): String = if ('\\' in brut) Json.decodeFromString("\"$brut\"") else brut

        /** Une chaîne, guillemet ouvrant pris, sans ses guillemets. */
        private fun lireChaine(): String =
            texteDe(StringBuilder().also { chaine(it) }.apply { setLength(length - 1) }.toString())

        /** Une valeur quelconque, dont [premier] est déjà pris. Rend le caractère qui la suit. */
        private fun valeur(premier: Char, sortie: StringBuilder?): Char {
            var c = premier
            var profondeur = 0
            while (true) {
                if (profondeur == 0 && (c == ',' || c == '}' || c == ']')) return c
                sortie?.append(c)
                if (sortie != null && sortie.length > TEXTE_MAX) throw TropGros()
                when (c) {
                    '"' -> chaine(sortie)
                    '{', '[' -> profondeur++
                    '}', ']' -> profondeur--
                }
                c = suivant()
            }
        }

        fun document(voulue: (String) -> Boolean, recue: (String, String) -> Unit): String {
            val sortie = StringBuilder("{")
            attendre('{')
            var c = suivant()
            while (c != '}') {
                require(c == '"') { "sauvegarde illisible" }
                val cle = lireChaine()
                attendre(':')
                val premier = suivant()
                if (cle == "images" && premier == '{') {
                    images(voulue, recue)
                    c = suivant()
                } else {
                    if (sortie.length > 1) sortie.append(',')
                    sortie.append(Json.encodeToString(cle)).append(':')
                    c = valeur(premier, sortie)
                }
                if (c == ',') c = suivant() else require(c == '}') { "sauvegarde illisible" }
            }
            return sortie.append('}').toString()
        }

        private fun images(voulue: (String) -> Boolean, recue: (String, String) -> Unit) {
            var c = suivant()
            while (c != '}') {
                require(c == '"') { "sauvegarde illisible" }
                val id = lireChaine()
                attendre(':')
                val premier = suivant()
                if (premier == '"' && voulue(id)) {
                    recue(id, lireChaine())
                    c = suivant()
                } else {
                    c = valeur(premier, null)
                }
                if (c == ',') c = suivant() else require(c == '}') { "sauvegarde illisible" }
            }
        }
    }
}

/**
 * Les photos d'une sauvegarde reçue, laissées dans leur fichier jusqu'à ce que l'import soit décidé :
 * celles d'un import annulé, ou de notes non choisies, ne s'installent pas pour rien.
 */
class ImagesRecues(private val oublier: () -> Unit = {}, private val ouvrir: () -> Reader) {

    /** [nouvelles] : celles qui n'étaient pas encore là. [toutes] : aucune n'a manqué à l'écriture. */
    data class Posees(val nouvelles: List<String>, val toutes: Boolean)

    /** Installe les images [voulues]. */
    fun poser(context: Context, voulues: Set<String>): Posees {
        val nouvelles = mutableListOf<String>()
        var toutes = true
        if (voulues.isNotEmpty()) try {
            ouvrir().use { source ->
                Sauvegarde.lire(source, voulues::contains) { id, contenu ->
                    val nouvelle = !ImageStore.existe(context, id)
                    if (!ImageStore.reposerChiffre(context, id, contenu)) toutes = false
                    else if (nouvelle) nouvelles += id
                }
            }
        } catch (e: Exception) {
            Log.e("ImagesRecues", "Photos de la sauvegarde illisibles", e)
            toutes = false
        }
        return Posees(nouvelles, toutes)
    }

    /** L'import est fini ou abandonné : le fichier reçu s'efface. */
    fun oublier() = oublier.invoke()
}
