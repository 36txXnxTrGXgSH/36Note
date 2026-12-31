package com.note36.app.web

import android.content.Context
import org.json.JSONObject

/**
 * Aiguillage des requêtes, et **seul endroit qui décide qui a le droit de lire**.
 *
 * L'ordre compte : l'autorisation est vérifiée avant tout appel à [WebApi], et il n'existe aucun
 * autre chemin vers les notes. Trois familles d'adresses seulement :
 *
 * 1. `/`, `/app.js`, `/app.css`, `/word.js`, `/word.css` — la coquille de la page. Publique, car elle ne contient aucune
 *    note : juste de quoi demander le code.
 * 2. `/api/appairer` — l'échange du code contre un jeton.
 * 3. `/api/…` — tout le reste, jeton obligatoire. Parmi elles, `/api/sync/…` ([SyncApi],
 *    synchronisation avec 36Note pour Windows) ne répond en plus qu'au téléphone lui-même — le
 *    câble USB avec `adb forward` — sauf réglage contraire (décision D-004).
 *
 * ## Le jeton voyage dans un en-tête, jamais dans un cookie
 * Un cookie serait renvoyé automatiquement par le navigateur, y compris sur une requête déclenchée
 * par un autre site ouvert dans un onglet voisin : c'est la faille CSRF, et elle suffirait à faire
 * effacer une note depuis une page piégée. Un en-tête, lui, ne s'ajoute que si notre propre code
 * JavaScript l'ajoute — et la politique d'origine du navigateur interdit à un autre site de le
 * faire.
 */
class WebRouter(private val context: Context, private val appairage: Pairing) {

    private val api = WebApi(context)
    private val sync = SyncApi(context)
    private val settings = (context.applicationContext as com.note36.app.Note36App).settings

    private companion object {
        val IPV4 = Regex("""^(\d{1,3}\.){3}\d{1,3}${'$'}""")
    }

    fun traiter(requete: HttpRequest): HttpResponse {
        // Aucun partage entre origines : seule la page servie par ce serveur peut l'appeler.
        if (requete.method == "OPTIONS") return HttpResponse(204)

        // Un nom de domaine n'est jamais légitime ici, et l'accepter ouvrirait une attaque
        // connue : « DNS rebinding ». Un site quelconque, visité depuis n'importe quel appareil
        // du réseau, fait pointer son propre nom vers l'adresse du téléphone ; son JavaScript
        // devient alors *de même origine* que le pont et peut lire toutes les réponses — donc
        // toutes les notes lisibles. Refuser tout ce qui n'est pas une adresse IP referme cette
        // porte.
        if (!hoteAcceptable(requete.header("Host"))) {
            return HttpResponse.erreur(403, "Hôte refusé")
        }

        return when {
            requete.path == "/" || requete.path == "/index.html" ->
                fichier("web/index.html", "text/html; charset=utf-8")

            requete.path == "/app.css" -> fichier("web/app.css", "text/css; charset=utf-8")
            requete.path == "/app.js" -> fichier("web/app.js", "application/javascript; charset=utf-8")
            requete.path == "/word.js" -> fichier("web/word.js", "application/javascript; charset=utf-8")
            requete.path == "/word.css" -> fichier("web/word.css", "text/css; charset=utf-8")
            requete.path == "/favicon.ico" -> HttpResponse(204)

            requete.path == "/api/appairer" -> appairer(requete)

            // Page de diagnostic : aucun JavaScript, aucun jeton délivré. Voir Diagnostic.kt.
            requete.path == "/diagnostic" -> when (requete.method) {
                "GET" -> Diagnostic.page(context, appairage, requete = requete)
                // Le formulaire du diagnostic est un formulaire HTML : il ne peut pas porter
                // `application/json`. Il est donc protégé autrement — par un jeton à usage unique
                // inscrit dans la page, qu'un site tiers ne peut pas connaître.
                "POST" -> Diagnostic.verifier(context, appairage, requete)
                else -> HttpResponse.erreur(405, "Méthode refusée")
            }

            // Synchronisation : la liaison n'est pas chiffrée, et elle transporte toute la base.
            // Elle est réservée par défaut au câble USB (connexion venue de 127.0.0.1) ; le refus
            // passe avant le jeton, pour ne rien apprendre à une machine du réseau.
            requete.path.startsWith("/api/sync/") -> when {
                !requete.depuisBoucleLocale && !settings.syncReseau.value -> HttpResponse.erreur(
                    403,
                    "Synchronisation réservée au câble USB : autorisez le Wi-Fi ou le Bluetooth " +
                        "dans les réglages du téléphone"
                )
                !appairage.autorise(requete.header("X-36-Jeton")) ->
                    HttpResponse.erreur(401, "Jeton absent ou invalide")
                else -> sync.traiter(requete)
            }

            requete.path.startsWith("/api/") -> {
                // La page annonce elle-même ses sondages sans personne devant.
                val actif = requete.header("X-36-Veille") == null
                if (!appairage.autorise(requete.header("X-36-Jeton"), actif)) {
                    HttpResponse.erreur(401, "Jeton absent ou invalide")
                } else {
                    api.traiter(requete)
                }
            }

            else -> HttpResponse.erreur(404, "Page inconnue")
        }
    }

    /**
     * Le corps de 32 Mo de `/api/sync/appliquer` n'est réservé qu'aux connexions que la
     * synchronisation admettrait : venues du téléphone (câble USB) ou réglage réseau actif, avec
     * un jeton valide. Appelé par [HttpServer] avant de lire le corps.
     */
    fun grosCorpsSyncAdmis(distante: java.net.InetAddress?, entetes: Map<String, String>): Boolean =
        (distante?.isLoopbackAddress == true || settings.syncReseau.value) &&
            appairage.autorise(entetes["x-36-jeton"])

    /** Les 24 Mo d'une image (`/api/image`) : même règle, un jeton valide d'abord. */
    fun grosCorpsImageAdmis(entetes: Map<String, String>): Boolean =
        appairage.autorise(entetes["x-36-jeton"], actif = entetes["x-36-veille"] == null)

    private fun appairer(requete: HttpRequest): HttpResponse {
        if (requete.method != "POST") return HttpResponse.erreur(405, "Méthode refusée")
        /*
         * ## Ce qui protège réellement l'appairage d'un site tiers : le type de contenu
         *
         * La menace est un formulaire HTML hébergé ailleurs, qui tirerait des milliers de
         * tentatives depuis le navigateur d'une personne du réseau. Or **un formulaire HTML ne
         * peut envoyer que trois types de contenu** : `x-www-form-urlencoded`, `multipart/form-data`
         * et `text/plain`. Jamais `application/json`. Et un `fetch` d'un autre site qui poserait
         * ce type déclencherait une requête préalable (`OPTIONS`) à laquelle nous ne répondons
         * par aucun en-tête d'autorisation : le navigateur bloque alors la vraie requête.
         *
         * Exiger `application/json` referme donc la porte à lui seul.
         *
         * ## Pourquoi il n'y a aucun contrôle d'`Origin` ici
         * Dans 36Messages, ce contrôle a coûté trois versions et deux jours. D'abord écrit comme
         * un refus pur — « toute requête portant `Origin` est suspecte » — alors que la
         * spécification Fetch impose cet en-tête sur **toute** requête non-GET, même de même
         * origine : plus personne ne pouvait s'appairer. Puis réécrit en comparaison
         * `Origin` == `Host` : correct en théorie, vérifié dans un vrai Chromium… et refusant
         * malgré tout un utilisateur réel, pour une raison qu'aucun test à distance ne permettait
         * d'observer. Un formulaire soumis par un navigateur envoie d'ailleurs `Origin: null`.
         *
         * La leçon est plus générale que ce fichier : **une défense redondante qui peut refuser
         * un utilisateur légitime coûte plus qu'elle ne rapporte**, surtout quand on ne peut pas
         * voir ce que reçoit la machine qui échoue. Le type de contenu, lui, ne dépend que de
         * nous. Ce que le navigateur envoie réellement est affiché par `/diagnostic`.
         */
        if (requete.header("Content-Type")?.startsWith("application/json") != true) {
            return HttpResponse.erreur(415, "Type de contenu refusé")
        }
        val corps = try {
            JSONObject(requete.bodyText)
        } catch (e: Exception) {
            return HttpResponse.erreur(400, "JSON illisible")
        }
        val jeton = appairage.appairer(
            corps.optString("code", ""),
            corps.optString("nom").takeIf { it.isNotBlank() }
        ) ?: return HttpResponse.erreur(
            403,
            if (appairage.sature()) "Trop de codes erronés : demandez un nouveau code sur le téléphone"
            else "Code incorrect"
        )
        WebBridge.publier(context, erreur = null)
        return HttpResponse.json(JSONObject().put("jeton", jeton).toString())
    }

    /**
     * L'en-tête `Host` désigne-t-il bien une adresse IP (ou `localhost`) ?
     *
     * Le port est retiré ; l'IPv6 littérale est acceptée par sa forme entre crochets.
     */
    private fun hoteAcceptable(hote: String?): Boolean {
        if (hote.isNullOrBlank()) return false
        val sansPort = when {
            hote.startsWith("[") -> hote.substringAfter('[').substringBefore(']')
            else -> hote.substringBefore(':')
        }
        if (sansPort.equals("localhost", ignoreCase = true)) return true
        return IPV4.matches(sansPort) || sansPort.contains(':')
    }

    private fun fichier(chemin: String, type: String): HttpResponse = try {
        val octets = context.assets.open(chemin).use { it.readBytes() }
        HttpResponse(200, type, octets)
    } catch (e: Exception) {
        HttpResponse.erreur(404, "Ressource absente")
    }
}
