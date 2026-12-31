package com.note36.app.web

import android.util.Base64
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.ConcurrentHashMap

/** Un navigateur autorisé. */
data class Client(
    val jeton: String,
    val nom: String,
    val depuis: Long,
    @Volatile var derniereActivite: Long
)

/**
 * Qui a le droit de lire les notes depuis un navigateur.
 *
 * Repris tel quel du pont web de 36Messages, où chacune des défenses ci-dessous répare une faille
 * trouvée en revue. Voir `docs/PONT-WEB.md`.
 *
 * ## Le modèle, en une phrase
 * Le téléphone affiche un code à six chiffres, valable le temps d'une session ; le navigateur
 * l'échange une fois contre un jeton aléatoire de 32 octets ; ensuite, chaque requête présente ce
 * jeton. Sans code, rien. Sans jeton, rien.
 *
 * ## Quatre défenses, et la raison de chacune
 * - **Une seconde d'attente par tentative.** C'est la défense qui compte. Sur un réseau local,
 *   sans elle, plusieurs milliers d'essais par seconde sont possibles : les 900 000 codes y
 *   passent en quelques minutes. Avec elle, il en reste moins de deux mille par demi-heure.
 * - **Trente échecs et le pont n'appaire plus rien** jusqu'à sa réouverture. C'est le plafond qui
 *   rend l'énumération sans espoir plutôt que simplement lente.
 * - **Comparaisons à temps constant.** Comparer deux chaînes avec `==` s'arrête au premier
 *   caractère différent : la durée de la réponse trahit alors le nombre de caractères corrects,
 *   et six chiffres se devinent à la chronométrie. `MessageDigest.isEqual` ne s'arrête jamais.
 * - **Les jetons meurent avec le pont.** Ils ne sont écrits nulle part. Couper le serveur, ou
 *   redémarrer le téléphone, invalide tout : un PC laissé chez quelqu'un d'autre ne garde aucun
 *   accès.
 *
 * Changer le code tous les cinq échecs est conservé, mais il faut savoir ce que cela vaut : cela
 * ne réduit pas la probabilité de succès par essai, cela retire une cible et en repose une
 * identique. Seuls le délai et le plafond protègent réellement.
 */
class Pairing {

    private val alea = SecureRandom()
    private val clients = ConcurrentHashMap<String, Client>()

    @Volatile
    var code: String = genererCode()
        private set

    /**
     * Échecs depuis le dernier bon code, et depuis l'ouverture du pont.
     *
     * Compteurs **atomiques** : le serveur traite jusqu'à huit connexions de front, et un simple
     * `echecs++` sur un champ `@Volatile` perd des incréments sous concurrence. Le compteur
     * n'atteignait alors jamais cinq, le code ne changeait jamais, et un attaquant pouvait
     * parcourir sans répétition les 900 000 valeurs possibles — succès garanti.
     */
    private val echecs = AtomicInteger(0)
    private val echecsTotaux = AtomicInteger(0)

    /** Nombre de navigateurs actuellement autorisés. */
    val nombreClients: Int get() = clients.size

    fun clients(): List<Client> = clients.values.sortedBy { it.depuis }

    /**
     * Échange un code contre un jeton. Renvoie `null` si le code est faux.
     *
     * Le nom est purement indicatif (il vient du navigateur, donc il n'est pas digne de
     * confiance) : il sert à distinguer deux PC dans la liste, rien de plus. Il est tronqué et
     * nettoyé avant d'être conservé.
     */
    fun appairer(codeFourni: String, nomAnnonce: String?): String? {
        // Plafond absolu : passé trente échecs, le pont n'appaire plus rien jusqu'à sa
        // réouverture. Sans lui, les trente minutes avant extinction automatique suffisaient
        // largement à épuiser l'espace des codes.
        if (echecsTotaux.get() >= ECHECS_ABSOLUS) return null

        /*
         * Une seconde d'attente sur chaque tentative, réussie ou non.
         *
         * C'est la seule défense qui compte vraiment ici. Changer le code tous les cinq échecs ne
         * réduit pas la probabilité par essai : cela retire une cible et en repose une identique.
         * Le délai, lui, ramène les milliers de tentatives par seconde possibles sur un réseau
         * local à une par seconde. L'attente a lieu sur le fil de la connexion, jamais sur celui
         * de l'interface.
         */
        try {
            Thread.sleep(DELAI_MS)
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
            return null
        }

        val propre = codeFourni.filter { it.isDigit() }
        val attendu = code
        val bon = MessageDigest.isEqual(
            propre.toByteArray(Charsets.UTF_8),
            attendu.toByteArray(Charsets.UTF_8)
        )
        if (!bon) {
            echecsTotaux.incrementAndGet()
            if (echecs.incrementAndGet() >= ESSAIS_MAX) regenererCode()
            return null
        }
        echecs.set(0)
        val jeton = genererJeton()
        val maintenant = System.currentTimeMillis()
        clients[jeton] = Client(
            jeton = jeton,
            nom = nettoyerNom(nomAnnonce),
            depuis = maintenant,
            derniereActivite = maintenant
        )
        activite = maintenant
        return jeton
    }

    /**
     * Le code est-il le bon ? **Sans** délivrer de jeton.
     *
     * Réservé à la page de diagnostic : elle doit pouvoir répondre « le serveur vous entend et le
     * code est bon » sans devenir une seconde porte d'entrée. Les mêmes compteurs, le même délai.
     */
    fun verifierSansAppairer(codeFourni: String): Boolean {
        if (echecsTotaux.get() >= ECHECS_ABSOLUS) return false
        try {
            Thread.sleep(DELAI_MS)
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
            return false
        }
        val propre = codeFourni.filter { it.isDigit() }
        val bon = MessageDigest.isEqual(
            propre.toByteArray(Charsets.UTF_8),
            code.toByteArray(Charsets.UTF_8)
        )
        if (!bon) {
            echecsTotaux.incrementAndGet()
            if (echecs.incrementAndGet() >= ESSAIS_MAX) regenererCode()
        } else {
            echecs.set(0)
        }
        return bon
    }

    /**
     * Le jeton présenté est-il valide ? Met à jour l'horodatage d'activité si oui, sauf pour une
     * page qui sonde sans personne devant ([actif] faux) : oubliée dans un onglet, elle garderait
     * sinon le pont ouvert, et les coffres avec, sans fin.
     */
    fun autorise(jeton: String?, actif: Boolean = true): Boolean {
        if (jeton.isNullOrEmpty()) return false
        // Parcours complet plutôt qu'un `get` direct : la durée ne dépend pas de la présence de
        // la clé. Ce n'est pas un temps rigoureusement constant — la comparaison sort tôt si les
        // longueurs diffèrent, et le parcours dépend du nombre de navigateurs — mais deviner
        // trente-deux octets tirés au hasard à la chronométrie n'est pas une menace sérieuse ;
        // le code à six chiffres, lui, l'était, d'où le délai imposé plus haut.
        var trouve: Client? = null
        for (client in clients.values) {
            if (MessageDigest.isEqual(
                    client.jeton.toByteArray(Charsets.UTF_8),
                    jeton.toByteArray(Charsets.UTF_8)
                )
            ) trouve = client
        }
        if (trouve != null && actif) {
            activite = System.currentTimeMillis()
            trouve.derniereActivite = activite
        }
        return trouve != null
    }

    fun revoquer(jeton: String) {
        clients.remove(jeton)
    }

    fun toutRevoquer() {
        activite = System.currentTimeMillis()
        clients.clear()
        regenererCode()
    }

    /**
     * Instant du dernier usage par un navigateur, pour l'extinction automatique.
     *
     * Gardé hors de la liste des navigateurs : la vider (« Déconnecter tous les navigateurs »)
     * ferait passer pour inutilisé un pont ouvert depuis longtemps, qui se couperait aussitôt.
     */
    fun derniereActivite(): Long = activite

    @Volatile
    private var activite = 0L

    /**
     * Prévenu à chaque changement de code, pour que l'écran des paramètres ne montre jamais un
     * code périmé — sans quoi l'utilisateur recopie un code déjà remplacé et brûle lui-même ses
     * essais.
     */
    @Volatile
    var surChangementDeCode: (() -> Unit)? = null

    fun regenererCode() {
        code = genererCode()
        echecs.set(0)
        try {
            surChangementDeCode?.invoke()
        } catch (e: Exception) {
        }
    }

    /** Remet les compteurs à zéro : réservé à l'ouverture du pont. */
    fun reinitialiserCompteurs() {
        echecs.set(0)
        echecsTotaux.set(0)
    }

    /**
     * Nouveau code, demandé à la main depuis le téléphone.
     *
     * Remet aussi les compteurs à zéro : c'est la seule porte de sortie quand trop de mauvais
     * codes ont bloqué l'appairage, et exiger de couper puis rouvrir le pont pour cela serait
     * une devinette de plus. Les navigateurs déjà appairés gardent leur jeton — changer le code
     * ne déconnecte personne, c'est « Déconnecter tous les navigateurs » qui le fait.
     */
    fun nouveauCode() {
        echecsTotaux.set(0)
        regenererCode()
    }

    /** Le pont refuse-t-il désormais tout appairage ? L'écran des paramètres le dit. */
    fun sature(): Boolean = echecsTotaux.get() >= ECHECS_ABSOLUS

    private fun genererCode(): String = (alea.nextInt(900_000) + 100_000).toString()

    private fun genererJeton(): String {
        val octets = ByteArray(32)
        alea.nextBytes(octets)
        return Base64.encodeToString(octets, Base64.NO_WRAP or Base64.URL_SAFE or Base64.NO_PADDING)
    }

    private fun nettoyerNom(brut: String?): String {
        val propre = brut.orEmpty().filter { it.isLetterOrDigit() || it == ' ' || it == '-' || it == '.' }
        return propre.take(40).ifBlank { "Navigateur" }
    }

    companion object {
        private const val ESSAIS_MAX = 5
        private const val ECHECS_ABSOLUS = 30
        private const val DELAI_MS = 1_000L
    }
}
