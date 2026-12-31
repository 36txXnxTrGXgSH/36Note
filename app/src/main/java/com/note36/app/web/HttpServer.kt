package com.note36.app.web

import android.util.Log
import java.io.BufferedOutputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URLDecoder
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/** Une requête reçue, déjà découpée. */
data class HttpRequest(
    val method: String,
    val path: String,
    val query: Map<String, String>,
    val headers: Map<String, String>,
    val body: ByteArray,
    /** Adresse de la machine qui a ouvert la connexion (`null` hors serveur, dans les tests). */
    val distante: InetAddress? = null
) {
    val bodyText: String get() = String(body, Charsets.UTF_8)

    /**
     * La connexion vient-elle du téléphone lui-même ? C'est le cas du câble USB avec
     * `adb forward` : le démon adb du téléphone se connecte à `127.0.0.1`.
     */
    val depuisBoucleLocale: Boolean get() = distante?.isLoopbackAddress == true
    fun header(name: String): String? = headers[name.lowercase()]
}

/** Une réponse à renvoyer. */
class HttpResponse(
    val status: Int = 200,
    val contentType: String = "application/json; charset=utf-8",
    val body: ByteArray = ByteArray(0),
    val headers: Map<String, String> = emptyMap(),
    /** Politique de sécurité propre à cette réponse ; sinon la politique stricte par défaut. */
    val csp: String? = null
) {
    companion object {
        fun json(texte: String, status: Int = 200) =
            HttpResponse(status, "application/json; charset=utf-8", texte.toByteArray(Charsets.UTF_8))

        fun text(texte: String, status: Int = 200) =
            HttpResponse(status, "text/plain; charset=utf-8", texte.toByteArray(Charsets.UTF_8))

        /** Page HTML de diagnostic : elle a besoin d'envoyer son propre formulaire. */
        fun htmlDiagnostic(texte: String) = HttpResponse(
            status = 200,
            contentType = "text/html; charset=utf-8",
            body = texte.toByteArray(Charsets.UTF_8),
            csp = "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; " +
                "base-uri 'none'; frame-ancestors 'none'"
        )

        /** Réponse binaire : une image servie au navigateur. */
        fun binaire(octets: ByteArray, type: String) =
            HttpResponse(200, type, octets)

        fun erreur(status: Int, message: String) =
            json("{\"erreur\":${quote(message)}}", status)

        fun quote(valeur: String): String {
            val sb = StringBuilder("\"")
            for (c in valeur) {
                when (c) {
                    '"' -> sb.append("\\\"")
                    '\\' -> sb.append("\\\\")
                    '\n' -> sb.append("\\n")
                    '\r' -> sb.append("\\r")
                    '\t' -> sb.append("\\t")
                    else -> if (c < ' ') sb.append("\\u%04x".format(c.code)) else sb.append(c)
                }
            }
            return sb.append('"').toString()
        }
    }
}

/** Une requête servie, telle que le téléphone l'a vue. */
data class Trace(
    val instant: Long,
    val methode: String,
    val chemin: String,
    val statut: Int,
    val dureeMs: Long
)

/**
 * Un serveur HTTP minuscule, écrit à la main sur `ServerSocket`.
 *
 * ## D'où vient ce fichier
 * Il est repris du pont web de 36Messages, où il a été corrigé sur six versions. Les bornes et
 * les réglages ci-dessous ne sont pas des précautions théoriques : chacun répare une panne
 * observée. Les modifier sans lire les commentaires revient à refaire les mêmes.
 *
 * ## Pourquoi pas une bibliothèque
 * NanoHTTPD et Ktor feraient l'affaire, mais elles pèsent chacune plusieurs centaines de
 * kilo-octets et, surtout, elles apportent leur propre surface d'attaque à l'intérieur d'une
 * application dont tout l'intérêt est de garder les notes pour soi. Ce qui suit tient en un
 * fichier lisible d'un bout à l'autre : HTTP/1.1, une connexion par fil, pas de « keep-alive »,
 * pas de « chunked », pas de WebSocket. C'est tout ce dont un navigateur a besoin ici.
 *
 * ## Bornes volontaires
 * - **Taille du corps plafonnée** : un `Content-Length` annoncé à deux gigaoctets ne doit pas
 *   pouvoir faire tomber le téléphone pour manque de mémoire.
 * - **Deux délais de lecture** : quatre secondes pour le premier octet, quinze pour la suite. Un
 *   navigateur ouvre des prises à l'avance sans rien y envoyer ; elles doivent libérer leur fil
 *   vite, alors qu'une requête déjà commencée mérite qu'on attende sa fin.
 * - **Budget global par requête** : vingt secondes, car un délai par lecture ne borne pas une
 *   connexion qui envoie un octet de temps en temps. Un gros corps, admis avec un jeton, a en plus
 *   le temps de passer à 50 Ko par seconde : en Bluetooth, une photo n'arrivait jamais.
 * - **Rien ne remonte d'un fil** : une `Error` (mémoire, pile) non attrapée fermerait 36Note, et
 *   une machine sans code peut en provoquer avec un simple JSON imbriqué cent mille fois.
 * - **Nombre de fils plafonné à huit**, file de seize, refus au-delà.
 */
class HttpServer(
    private val port: Int,
    /**
     * Journal des requêtes réellement reçues.
     *
     * Sans lui, quand le navigateur n'affiche rien, il est impossible de savoir si la requête est
     * seulement arrivée jusqu'au téléphone. C'est la question qui coupe le problème en deux.
     */
    private val journal: ((Trace) -> Unit)? = null,
    /**
     * Le plafond de corps relevé de `/api/sync/appliquer` ([CORPS_MAX_SYNC]) est-il admis pour
     * cette connexion (adresse distante, en-têtes) ? Décidé **avant** de réserver la mémoire du
     * corps, pour qu'une machine non admise (réseau sans le réglage, ou sans jeton) ne puisse pas
     * faire réserver 32 Mo par connexion. Refusé par défaut : le plafond ordinaire s'applique.
     */
    private val grosCorpsSync: (InetAddress?, Map<String, String>) -> Boolean = { _, _ -> false },
    /**
     * Même question pour une image (`/api/image`, [CORPS_MAX_IMAGE]), d'après les en-têtes. Décide
     * aussi, pour tout corps, du temps accordé en plus sur une liaison lente.
     */
    private val grosCorpsImage: (Map<String, String>) -> Boolean = { false },
    /** Temps accordé à une requête ordinaire. */
    private val budgetMs: Long = REQUETE_MAX_MS,
    private val handler: (HttpRequest) -> HttpResponse
) {

    private val running = AtomicBoolean(false)
    private var serverSocket: ServerSocket? = null

    /**
     * Vivier borné, file bornée, refus franc au-delà.
     *
     * ## Trois réglages, et le prix payé pour chacun
     * - **File bornée.** `newFixedThreadPool` empile dans une file sans limite : dix mille
     *   connexions ouvertes faisaient dix mille prises en attente, de quoi épuiser les
     *   descripteurs du processus et faire échouer l'écriture du fichier de notes.
     * - **⚠️ Fils au cœur = fils au maximum.** `ThreadPoolExecutor` ne crée un fil au-delà du
     *   *cœur* que lorsque la file est **pleine**. Avec un cœur à 2 et une file de 16, seules
     *   **deux** connexions étaient servies à la fois, quoi qu'il arrive. Or un navigateur
     *   *préconnecte* : il ouvre des prises à l'avance et n'y envoie rien. Ces prises muettes
     *   occupaient les deux fils jusqu'à expiration du délai de lecture, et la requête utile
     *   attendait derrière — quarante-cinq secondes, mesurées. Vu de l'utilisateur : « il ne se
     *   passe rien ». `allowCoreThreadTimeOut` rend les huit fils temporaires, donc gratuits au
     *   repos.
     * - **Refus franc.** Un gestionnaire de refus silencieux laissait la prise ouverte et jamais
     *   servie : le navigateur attendait indéfiniment. `AbortPolicy` lève, et la boucle
     *   d'acceptation referme la prise.
     */
    private val pool = ThreadPoolExecutor(
        8, 8, 30, TimeUnit.SECONDS, ArrayBlockingQueue(16), ThreadPoolExecutor.AbortPolicy()
    ).apply { allowCoreThreadTimeOut(true) }
    private var accepteur: Thread? = null

    val estActif: Boolean get() = running.get()

    fun start() {
        if (running.getAndSet(true)) return
        val socket = ServerSocket()
        socket.reuseAddress = true
        socket.bind(InetSocketAddress(port))
        serverSocket = socket
        accepteur = Thread({
            while (running.get()) {
                try {
                    val client = socket.accept()
                    // Le délai est posé AVANT la mise en file : une connexion qui attend son
                    // tour ne doit pas pouvoir attendre sans limite.
                    client.soTimeout = PREMIER_OCTET_MS
                    try {
                        pool.execute { servir(client) }
                    } catch (refus: Throwable) {
                        try { client.close() } catch (ignore: Exception) { }
                    }
                } catch (e: Exception) {
                    if (running.get()) Log.w(TAG, "connexion refusée : ${e.javaClass.simpleName}")
                }
            }
        }, "36note-web").also { it.start() }
    }

    fun stop() {
        if (!running.getAndSet(false)) return
        try {
            serverSocket?.close()
        } catch (e: Exception) {
        }
        serverSocket = null
        pool.shutdownNow()
        try {
            pool.awaitTermination(2, TimeUnit.SECONDS)
        } catch (e: InterruptedException) {
        }
    }

    private fun servir(client: Socket) {
        val debut = System.currentTimeMillis()
        var methode = "?"
        var chemin = "?"
        var statut = 0
        try {
            // Court pour le premier octet, plus long ensuite : une prise ouverte puis laissée
            // muette — la préconnexion d'un navigateur — doit libérer son fil vite, alors qu'une
            // requête déjà commencée mérite qu'on attende sa suite.
            client.soTimeout = PREMIER_OCTET_MS
            val entree = client.getInputStream().buffered()
            val requete = lire(entree, client)
            val reponse = if (requete == null) {
                HttpResponse.erreur(400, "Requête illisible")
            } else {
                methode = requete.method
                chemin = requete.path
                try {
                    handler(requete)
                } catch (t: Throwable) {
                    Log.e(TAG, "traitement en échec", t)
                    HttpResponse.erreur(500, "Erreur interne")
                }
            }
            statut = reponse.status
            ecrire(client, reponse)
        } catch (e: SocketTimeoutException) {
            // Connexion ouverte sans rien envoyer : on la referme sans bruit.
        } catch (t: Throwable) {
            Log.w(TAG, "connexion interrompue : ${t.javaClass.simpleName}")
        } finally {
            try {
                client.close()
            } catch (e: Exception) {
            }
            // Même une requête illisible ou interrompue est consignée : c'est précisément
            // celle-là qui explique un écran qui ne bouge pas.
            try {
                journal?.invoke(
                    Trace(debut, methode, chemin, statut, System.currentTimeMillis() - debut)
                )
            } catch (e: Exception) {
            }
        }
    }

    private fun lire(entree: InputStream, client: Socket): HttpRequest? {
        // Budget global : `soTimeout` est un délai PAR lecture, donc un octet toutes les quatorze
        // secondes maintenait la connexion vivante pour toujours.
        val echeance = System.currentTimeMillis() + budgetMs
        val ligneRequete = lireLigne(entree) ?: return null
        // La requête a commencé : on redevient patient pour le reste.
        try {
            client.soTimeout = LECTURE_MAX_MS
        } catch (e: Exception) {
        }
        val morceaux = ligneRequete.split(' ')
        if (morceaux.size < 2) return null
        val method = morceaux[0].uppercase()
        val cible = morceaux[1]

        val headers = HashMap<String, String>()
        // Le garde-fou porte sur le NOMBRE DE LIGNES LUES, pas sur la taille de la table : répéter
        // le même en-tête, ou envoyer des lignes sans deux-points, laissait sinon une connexion
        // occuper un fil indéfiniment. Huit connexions de ce genre suffisaient à figer le pont.
        var lignes = 0
        while (true) {
            if (++lignes > LIGNES_MAX) return null
            if (System.currentTimeMillis() > echeance) return null
            val ligne = lireLigne(entree) ?: return null
            if (ligne.isEmpty()) break
            val separateur = ligne.indexOf(':')
            if (separateur > 0) {
                headers[ligne.substring(0, separateur).trim().lowercase()] =
                    ligne.substring(separateur + 1).trim()
            }
        }

        // `-1` passait le test « trop gros » et faisait lever `ByteArray(-1)`.
        val taille = headers["content-length"]?.toIntOrNull() ?: 0
        // L'envoi d'une image garde sa résolution d'origine (1.24) : plafond relevé pour lui seul,
        // et pour l'application d'une synchronisation, qui transporte des images chiffrées.
        val plafond = when (cible.substringBefore('?')) {
            "/api/image" -> if (grosCorpsImage(headers)) CORPS_MAX_IMAGE else CORPS_MAX
            "/api/sync/appliquer" ->
                if (grosCorpsSync(client.inetAddress, headers)) CORPS_MAX_SYNC else CORPS_MAX
            else -> CORPS_MAX
        }
        if (taille < 0 || taille > plafond) return null
        // Vingt secondes ne suffisent pas à une photo de 2 Mo en Bluetooth. Sans jeton valide, le
        // budget reste court : huit envois qui traînent figeraient le pont.
        val limite = if (taille > CORPS_MAX || (taille > 0 && grosCorpsImage(headers))) {
            echeance + taille / OCTETS_PAR_MS_MIN
        } else echeance
        val corps = ByteArray(taille)
        var lus = 0
        while (lus < taille) {
            if (System.currentTimeMillis() > limite) return null
            val n = entree.read(corps, lus, taille - lus)
            if (n <= 0) return null
            lus += n
        }

        val separateur = cible.indexOf('?')
        val chemin = if (separateur >= 0) cible.substring(0, separateur) else cible
        val query = if (separateur >= 0) decouperQuery(cible.substring(separateur + 1)) else emptyMap()
        return HttpRequest(method, decoder(chemin), query, headers, corps, client.inetAddress)
    }

    private fun lireLigne(entree: InputStream): String? {
        val tampon = ByteArrayOutputStream()
        while (true) {
            val c = entree.read()
            if (c == -1) return if (tampon.size() == 0) null else tampon.toString("UTF-8")
            if (c == '\n'.code) {
                val texte = tampon.toString("UTF-8")
                return texte.removeSuffix("\r")
            }
            tampon.write(c)
            if (tampon.size() > LIGNE_MAX) return null
        }
    }

    private fun decouperQuery(brut: String): Map<String, String> {
        val resultat = HashMap<String, String>()
        for (paire in brut.split('&')) {
            if (paire.isEmpty()) continue
            val egal = paire.indexOf('=')
            if (egal < 0) resultat[decoder(paire)] = ""
            else resultat[decoder(paire.substring(0, egal))] = decoder(paire.substring(egal + 1))
        }
        return resultat
    }

    private fun decoder(valeur: String): String = try {
        URLDecoder.decode(valeur, "UTF-8")
    } catch (e: Exception) {
        valeur
    }

    private fun ecrire(client: Socket, reponse: HttpResponse) {
        val sortie = BufferedOutputStream(client.getOutputStream())
        val entete = buildString {
            append("HTTP/1.1 ").append(reponse.status).append(' ')
                .append(libelle(reponse.status)).append("\r\n")
            append("Content-Type: ").append(sansSautDeLigne(reponse.contentType)).append("\r\n")
            append("Content-Length: ").append(reponse.body.size).append("\r\n")
            append("Connection: close\r\n")
            // Pas de mise en cache : une page mise en cache continuerait d'afficher les notes
            // après la coupure du pont, et le navigateur les garderait sur le disque du PC.
            append("Cache-Control: no-store\r\n")
            append("X-Content-Type-Options: nosniff\r\n")
            append("Referrer-Policy: no-referrer\r\n")
            // Défense en profondeur : même si une injection passait dans la page, elle ne
            // pourrait rien envoyer vers un serveur extérieur.
            append("Content-Security-Policy: ")
            append(sansSautDeLigne(reponse.csp ?: CSP_PAR_DEFAUT)).append("\r\n")
            for ((cle, valeur) in reponse.headers) {
                append(cle).append(": ").append(sansSautDeLigne(valeur)).append("\r\n")
            }
            append("\r\n")
        }
        sortie.write(entete.toByteArray(Charsets.UTF_8))
        sortie.write(reponse.body)
        sortie.flush()
    }

    /**
     * Retire tout ce qui pourrait couper la réponse en deux.
     *
     * Un en-tête contenant `\r\n` termine la réponse et laisse écrire la suivante : la page
     * injectée serait servie par notre propre origine. Certaines valeurs répondues viennent du
     * contenu des notes — un titre, par exemple — donc le filtre est ici, au dernier moment, et
     * pas seulement chez l'appelant.
     */
    private fun sansSautDeLigne(valeur: String): String =
        valeur.filter { it != '\r' && it != '\n' }.take(512)

    private fun libelle(status: Int): String = when (status) {
        200 -> "OK"
        204 -> "No Content"
        400 -> "Bad Request"
        401 -> "Unauthorized"
        403 -> "Forbidden"
        404 -> "Not Found"
        405 -> "Method Not Allowed"
        409 -> "Conflict"
        413 -> "Payload Too Large"
        415 -> "Unsupported Media Type"
        423 -> "Locked"
        429 -> "Too Many Requests"
        500 -> "Internal Server Error"
        507 -> "Insufficient Storage"
        else -> "OK"
    }

    companion object {
        private const val TAG = "36NoteWeb"
        private const val CSP_PAR_DEFAUT =
            // `blob:` est nécessaire aux images : elles sont récupérées par `fetch` — seul moyen
            // d'y joindre le jeton, qu'un `<img src>` n'enverrait pas — puis affichées depuis un
            // objet local. Sans lui, les images sont bloquées sans message visible.
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; " +
                "connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
        private const val LECTURE_MAX_MS = 15_000
        private const val PREMIER_OCTET_MS = 4_000
        private const val REQUETE_MAX_MS = 20_000L

        /** Débit en dessous duquel un gros corps est abandonné. */
        private const val OCTETS_PAR_MS_MIN = 50L
        private const val LIGNE_MAX = 8 * 1024
        private const val LIGNES_MAX = 100

        /**
         * Corps maximal d'une requête : quatre mégaoctets.
         *
         * Plus généreux que pour 36Messages (deux) parce qu'ici le corps porte une note entière,
         * tableau compris — un CSV de plusieurs milliers de lignes réimporté depuis le PC tient
         * largement dedans, et rien de plus gros n'a de sens dans un bloc-notes.
         */
        const val CORPS_MAX = 4 * 1024 * 1024

        /**
         * Corps maximal d'un envoi d'image (`/api/image`) : 24 Mo, soit un fichier de 16 Mo
         * (`ImageStore.OCTETS_MAX`) une fois en base64 dans du JSON. Au-delà, la page réencode.
         */
        const val CORPS_MAX_IMAGE = 24 * 1024 * 1024

        /**
         * Corps maximal d'une application de synchronisation (`/api/sync/appliquer`) : 32 Mo,
         * de quoi porter une image de 16 Mo chiffrée (base64) avec les éléments qui la citent.
         * Le PC envoie ses images une à une au-delà.
         */
        const val CORPS_MAX_SYNC = 32 * 1024 * 1024
    }
}
