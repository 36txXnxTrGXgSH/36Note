package com.note36.app.partage

import android.graphics.BitmapFactory
import android.util.Log
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.SocketTimeoutException
import java.net.URI
import java.net.URL
import kotlinx.coroutines.Dispatchers
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.coroutines.withContext

/**
 * L'aperçu d'un lien partagé : image, titre, nom du site.
 *
 * ## ⚠️ C'est la seule connexion sortante de 36Note
 * Jusqu'à la 1.6, l'application n'ouvrait **aucune** connexion vers l'extérieur : le serveur du
 * pont web en recevait, et c'était tout. Récupérer un aperçu oblige à interroger le site du lien
 * — ce site apprend donc qu'un téléphone vient de consulter cette page. D'où trois règles :
 *
 * 1. **L'utilisateur le voit et le décide** : un interrupteur dans l'écran de partage, retenu
 *    d'une fois sur l'autre, et le même dans les réglages.
 * 2. **On ne contacte que le site du lien**, et l'hébergeur de son image. Aucun service
 *    intermédiaire d'aperçus : il apprendrait tous les liens que l'on garde.
 * 3. **On ne contacte jamais le réseau local.** Un lien partagé pourrait viser
 *    `http://192.168.1.1/…` — la box, une caméra. L'adresse est résolue et refusée si elle est
 *    privée, locale ou de bouclage, à chaque redirection, pas seulement à la première.
 *
 * ## Ce qui ne marchera pas toujours, et pourquoi
 * Les aperçus reposent sur les balises OpenGraph (`og:image`, `og:title`) que les sites
 * publient pour les moteurs de partage. X (Twitter) ne les sert qu'à une liste de robots
 * approuvés : se faire passer pour l'un d'eux serait un mensonge, donc un tweet donnera souvent
 * un lien sans image. YouTube, les articles de presse et la plupart des sites répondent.
 *
 * Une vidéo ne se lit pas dans une note : son aperçu est sa vignette, marquée comme vidéo, et
 * l'adresse reste là pour l'ouvrir.
 */
object ApercuLien {

    /**
     * Trace de mise au point, **seulement dans une version de développement** : elle nomme le site
     * d'un lien partagé, et le journal système d'une version publiée n'a pas à garder la liste des
     * sites que l'on a enregistrés dans ses notes.
     */
    private fun journal(message: String) {
        if (com.note36.app.BuildConfig.DEBUG) Log.i(TAG, message)
    }


    private const val TAG = "36NoteApercu"

    /** Ce qu'on a pu apprendre d'une page. */
    data class Apercu(
        val titre: String? = null,
        val image: String? = null,
        val video: Boolean = false,
        val site: String? = null,
        /** Dimensions annoncées de l'image, quand la source les donne. */
        val largeur: Int? = null,
        val hauteur: Int? = null
    ) {
        /** Légende posée sous l'image : titre, site, et la mention vidéo le cas échéant. */
        val legende: String
            get() = listOfNotNull(
                if (video) "▶ Vidéo" else null,
                titre,
                site
            ).distinct().joinToString(" · ")
    }

    /**
     * En dessous de 300 × 300 pixels, une image d'aperçu n'est presque jamais le contenu partagé :
     * c'est un logo, une icône, une photo de profil. Mieux vaut pas d'image qu'une fausse.
     */
    const val COTE_MIN = 300

    fun assezGrande(largeur: Int, hauteur: Int): Boolean = largeur >= COTE_MIN && hauteur >= COTE_MIN

    private const val HTML_MAX = 512 * 1024
    private const val JSON_MAX = 512 * 1024
    private const val IMAGE_MAX = 10 * 1024 * 1024
    private const val REDIRECTIONS_MAX = 5
    private const val DELAI_CONNEXION_MS = 6_000
    private const val DELAI_LECTURE_MS = 9_000

    /** Temps accordé à tout un téléchargement : le délai de lecture ne vaut que d'un octet au suivant. */
    private const val DELAI_TOTAL_MS = 20_000L

    /**
     * Identité annoncée aux sites.
     *
     * Honnête : c'est 36Note, pas un navigateur ni le robot d'un réseau social. Certains sites
     * répondront moins bien ; c'est le prix de ne pas mentir sur qui les interroge.
     */
    private const val AGENT = "Mozilla/5.0 (Linux; Android) 36Note (apercu de lien)"

    // ---------------------------------------------------------------- réseau

    /** Récupère l'aperçu d'une page. `null` si rien d'exploitable n'a pu être lu. */
    suspend fun recuperer(url: String): Apercu? = withContext(Dispatchers.IO) {
        // Un tweet : la source d'X faite pour les tweets intégrés, plus fiable que sa page.
        idTweet(url)?.let { id ->
            val tweet = runCatching {
                lire(adresseTweet(id), Attendu.JSON, JSON_MAX)
            }.onFailure { Log.w(TAG, "Tweet illisible : ${it.javaClass.simpleName}") }.getOrNull()
            val apercu = tweet?.let { analyserTweet(String(it.octets, Charsets.UTF_8)) }
            journal( "Tweet : ${if (apercu?.image != null) "image ${apercu.largeur}x${apercu.hauteur}" else "aucune image"}")
            if (apercu?.image != null) return@withContext apercu
        }

        val page = runCatching { lire(url, Attendu.HTML, HTML_MAX) }
            .onFailure { Log.w(TAG, "Page illisible : ${it.javaClass.simpleName}") }
            .getOrNull()
        // Une page mal faite donne un aperçu en moins, jamais un partage perdu.
        var apercu = page?.let {
            runCatching { analyser(String(it.octets, Charsets.UTF_8), it.urlFinale) }
                .onFailure { e -> Log.w(TAG, "Aperçu illisible : ${e.javaClass.simpleName}") }
                .getOrNull()
        }
        journal( "Page ${hoteDe(url)} : ${if (page == null) "non lue" else if (apercu?.image != null) "image annoncée" else "aucune image retenue"}")

        // YouTube publie sa vignette à une adresse prévisible : elle sert de secours quand la page
        // n'a rien donné, sans rien demander de plus qu'à YouTube.
        idYoutube(url)?.let { id ->
            val base = apercu ?: Apercu(site = "YouTube")
            apercu = base.copy(
                image = base.image ?: "https://i.ytimg.com/vi/$id/hqdefault.jpg",
                video = true,
                site = base.site ?: "YouTube"
            )
        }
        apercu?.takeIf { it.image != null || it.titre != null }
    }

    /** Télécharge une image d'aperçu. `null` si elle est absente, trop lourde ou refusée. */
    suspend fun telechargerImage(url: String): ByteArray? = withContext(Dispatchers.IO) {
        val octets = runCatching { lire(url, Attendu.IMAGE, IMAGE_MAX)?.octets }
            .onFailure { Log.w(TAG, "Image d'aperçu indisponible : ${it.javaClass.simpleName}") }
            .getOrNull()
        if (octets == null) {
            journal( "Image ${hoteDe(url)} : non téléchargée")
            return@withContext null
        }
        // Les dimensions réelles, lues sans décoder l'image : c'est la vérification qui compte,
        // les dimensions annoncées par une page pouvant manquer ou mentir.
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(octets, 0, octets.size, options)
        journal( "Image ${hoteDe(url)} : ${options.outWidth}x${options.outHeight}, ${octets.size} octets")
        octets.takeIf { assezGrande(options.outWidth, options.outHeight) }
    }

    private fun hoteDe(url: String): String = runCatching { URI(url).host }.getOrNull() ?: "?"

    private enum class Attendu { HTML, IMAGE, JSON }

    private class Reponse(val octets: ByteArray, val urlFinale: String)

    /**
     * Lecture bornée d'une adresse, redirections suivies **à la main**.
     *
     * `HttpURLConnection` sait suivre les redirections tout seul — et c'est justement ce qu'il
     * ne faut pas le laisser faire : une page publique peut rediriger vers une adresse du réseau
     * local, et la vérification faite sur l'adresse de départ ne vaudrait plus rien. Chaque étape
     * est donc revérifiée.
     */
    private fun lire(depart: String, attendu: Attendu, maximum: Int): Reponse? {
        val html = attendu == Attendu.HTML
        val echeance = System.currentTimeMillis() + DELAI_TOTAL_MS
        var adresse = depart
        repeat(REDIRECTIONS_MAX + 1) {
            val url = URL(adresse)
            if (url.protocol != "https" && url.protocol != "http") return null
            if (!destinationAutorisee(url.host)) {
                Log.w(TAG, "Destination refusée : réseau local ou adresse invalide")
                return null
            }

            val connexion = (url.openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = DELAI_CONNEXION_MS
                readTimeout = DELAI_LECTURE_MS
                setRequestProperty("User-Agent", AGENT)
                setRequestProperty("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.6")
                setRequestProperty(
                    "Accept",
                    when (attendu) {
                        Attendu.HTML -> "text/html,application/xhtml+xml"
                        Attendu.IMAGE -> "image/*"
                        Attendu.JSON -> "application/json"
                    }
                )
            }
            try {
                val code = connexion.responseCode
                if (code in 300..399) {
                    val suivante = connexion.getHeaderField("Location") ?: return null
                    adresse = URL(url, suivante).toString()
                    return@repeat
                }
                if (code !in 200..299) {
                    journal( "${url.host} a répondu $code")
                    return null
                }

                val type = connexion.contentType.orEmpty().lowercase()
                val typeAttendu = when (attendu) {
                    Attendu.HTML -> type.contains("html")
                    Attendu.IMAGE -> type.startsWith("image/")
                    Attendu.JSON -> type.contains("json")
                }
                if (!typeAttendu) {
                    journal( "${url.host} : type inattendu « $type »")
                    return null
                }
                if (connexion.contentLengthLong > maximum) return null

                val octets = connexion.inputStream.use { lireBorne(it, maximum, arreterApresHead = html, echeance) }
                    ?: return null
                return Reponse(octets, adresse)
            } finally {
                connexion.disconnect()
            }
        }
        return null
    }

    /**
     * Lit au plus [maximum] octets.
     *
     * Pour une page HTML, on s'arrête après `</head>` : les balises d'aperçu sont toutes dans
     * l'en-tête, et télécharger le corps d'un long article pour rien gaspillerait les données
     * mobiles de l'utilisateur. Une image trop lourde, elle, est abandonnée plutôt que tronquée.
     *
     * Passé [echeance], la lecture est abandonnée : un serveur qui envoie un octet de temps en temps
     * retiendrait l'ajout du lien sans fin.
     */
    internal fun lireBorne(
        flux: java.io.InputStream,
        maximum: Int,
        arreterApresHead: Boolean,
        echeance: Long
    ): ByteArray? {
        val sortie = ByteArrayOutputStream()
        val tampon = ByteArray(16 * 1024)
        while (true) {
            val lus = flux.read(tampon)
            if (lus < 0) break
            if (System.currentTimeMillis() > echeance) throw SocketTimeoutException("page trop lente")
            sortie.write(tampon, 0, lus)
            if (sortie.size() > maximum) {
                return if (arreterApresHead) sortie.toByteArray().copyOf(maximum) else null
            }
            if (arreterApresHead && sortie.toString("UTF-8").contains("</head>", ignoreCase = true)) break
        }
        return sortie.toByteArray()
    }

    /**
     * Cette destination est-elle sur Internet, et pas sur le réseau local ?
     *
     * Toutes les adresses du nom sont examinées : un nom qui résout à la fois vers une adresse
     * publique et une adresse privée est refusé, puisqu'on ne choisit pas laquelle la connexion
     * utilisera.
     *
     * Limite assumée : entre cette vérification et la connexion, un serveur de noms malveillant
     * pourrait changer sa réponse. Pour une requête de lecture, lancée par l'utilisateur sur un
     * lien qu'il a lui-même choisi, le risque résiduel est accepté.
     */
    fun destinationAutorisee(hote: String?): Boolean {
        if (hote.isNullOrBlank()) return false
        val adresses = runCatching { InetAddress.getAllByName(hote) }.getOrNull() ?: return false
        return adresses.isNotEmpty() && adresses.none { estLocale(it) }
    }

    fun estLocale(adresse: InetAddress): Boolean {
        if (adresse.isLoopbackAddress || adresse.isLinkLocalAddress || adresse.isSiteLocalAddress ||
            adresse.isAnyLocalAddress || adresse.isMulticastAddress
        ) return true
        val octets = adresse.address
        return when (adresse) {
            // 100.64.0.0/10 : l'espace partagé des opérateurs, que `isSiteLocalAddress` ignore.
            is Inet4Address -> (octets[0].toInt() and 0xFF) == 100 && (octets[1].toInt() and 0xC0) == 64
            // fc00::/7 : l'équivalent IPv6 des adresses privées.
            is Inet6Address -> (octets[0].toInt() and 0xFE) == 0xFC
            else -> false
        }
    }

    // ---------------------------------------------------------------- analyse (pure)

    private val BALISE_META = Regex("""<meta\b[^>]*>""", RegexOption.IGNORE_CASE)
    private val ATTRIBUT = Regex("""([a-zA-Z:_-]+)\s*=\s*("([^"]*)"|'([^']*)')""")
    private val TITRE_HTML = Regex("""<title[^>]*>(.*?)</title>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))

    /**
     * Lit les balises d'aperçu d'une page.
     *
     * Une expression régulière et non un analyseur HTML : on ne cherche qu'une poignée de
     * balises `<meta>` dans l'en-tête, et embarquer une bibliothèque d'analyse pour cela
     * alourdirait l'application de centaines de kilo-octets. Les attributs sont lus dans
     * n'importe quel ordre, entre guillemets simples ou doubles.
     */
    fun analyser(html: String, urlPage: String): Apercu {
        val metas = mutableMapOf<String, String>()
        BALISE_META.findAll(html).forEach { balise ->
            val attributs = ATTRIBUT.findAll(balise.value).associate { m ->
                m.groupValues[1].lowercase() to (m.groupValues[3].ifEmpty { m.groupValues[4] })
            }
            val cle = (attributs["property"] ?: attributs["name"])?.lowercase() ?: return@forEach
            val valeur = attributs["content"]?.let { entites(it).trim() } ?: return@forEach
            if (valeur.isNotEmpty()) metas.putIfAbsent(cle, valeur)
        }

        val image = listOf("og:image:secure_url", "og:image", "og:image:url", "twitter:image", "twitter:image:src")
            .firstNotNullOfOrNull { metas[it] }
            ?.let { absolue(it, urlPage) }
            ?.takeIf { imagePertinente(urlPage, it) }
            // Dimensions annoncées trop petites : inutile de télécharger un logo pour le jeter.
            ?.takeIf {
                val l = metas["og:image:width"]?.toIntOrNull()
                val h = metas["og:image:height"]?.toIntOrNull()
                l == null || h == null || assezGrande(l, h)
            }

        val titre = listOf("og:title", "twitter:title").firstNotNullOfOrNull { metas[it] }
            ?: TITRE_HTML.find(html)?.groupValues?.get(1)?.let { entites(it).trim() }?.takeIf { it.isNotEmpty() }

        val video = metas["og:type"]?.startsWith("video") == true ||
            metas.containsKey("og:video") || metas.containsKey("og:video:url") ||
            metas.containsKey("twitter:player")

        return Apercu(
            titre = titre?.take(200),
            image = image,
            video = video,
            site = metas["og:site_name"]?.take(80) ?: Partage.hote(urlPage),
            largeur = metas["og:image:width"]?.toIntOrNull(),
            hauteur = metas["og:image:height"]?.toIntOrNull()
        )
    }

    private val HOTES_X = setOf("x.com", "twitter.com", "mobile.twitter.com", "mobile.x.com")

    /** Chemins d'images de X qui montrent vraiment le contenu d'un message. */
    private val MEDIAS_X = listOf(
        "/media/", "/amplify_video_thumb/", "/ext_tw_video_thumb/", "/tweet_video_thumb/", "/card_img/"
    )

    /**
     * L'image annoncée par la page montre-t-elle vraiment ce qu'on partage ?
     *
     * ## Le cas de X (Twitter)
     * X remplit toujours `og:image`, même quand le message n'a pas d'image : il y met alors la
     * **photo de profil** de l'auteur, et quand il refuse de servir la page, son **logo**. Les
     * deux se sont retrouvés dans des notes comme « aperçu » du tweet — la mauvaise image. On
     * n'accepte donc, pour X, que les vraies images d'un message (photos, vignettes de vidéo,
     * cartes de lien), toutes servies par `pbs.twimg.com`. Pas d'image vaut mieux qu'une fausse.
     */
    fun imagePertinente(urlPage: String, image: String): Boolean {
        val hotePage = runCatching { URI(urlPage).host?.lowercase()?.removePrefix("www.") }.getOrNull()
        if (hotePage !in HOTES_X) return true
        val uri = runCatching { URI(image) }.getOrNull() ?: return false
        return uri.host?.lowercase() == "pbs.twimg.com" && MEDIAS_X.any { uri.path.orEmpty().startsWith(it) }
    }

    /** Identifiant d'un tweet : `x.com/compte/status/123…`, avec ou sans paramètres. */
    fun idTweet(url: String): String? {
        val uri = runCatching { URI(url) }.getOrNull() ?: return null
        val hote = uri.host?.lowercase()?.removePrefix("www.") ?: return null
        if (hote !in HOTES_X) return null
        val morceaux = uri.path.orEmpty().split('/').filter { it.isNotEmpty() }
        val index = morceaux.indexOfFirst { it == "status" || it == "statuses" }
        return morceaux.getOrNull(index + 1)?.takeIf { index >= 0 && it.all(Char::isDigit) && it.length in 1..25 }
    }

    /**
     * Adresse de la notice d'un tweet sur `cdn.syndication.twimg.com`.
     *
     * ## Pourquoi pas la page du tweet
     * C'est le service d'X lui-même, celui qu'interrogent les tweets intégrés dans les sites. Il
     * répond par du JSON qui **nomme** les photos du message et leurs dimensions : plus rien à
     * deviner dans des balises que X remplit de la photo de profil ou de son logo selon les cas.
     * Aucun intermédiaire : la requête reste chez X, comme l'image qu'on télécharge ensuite.
     *
     * Sans le jeton, le service répond parfois `{}` : il est recalculé comme le fait X.
     */
    fun adresseTweet(id: String): String = "https://cdn.syndication.twimg.com/tweet-result?id=$id&lang=fr&token=${jetonTweet(id)}"

    /** `((id / 1e15) × π).toString(36)` sans les zéros ni le point — le calcul du widget d'X. */
    fun jetonTweet(id: String): String {
        val valeur = (id.toDouble() / 1e15) * Math.PI
        return enBase36(valeur).replace(Regex("(0+|\\.)"), "")
    }

    /**
     * Écriture d'un nombre réel en base 36, **à l'identique** de `Number.prototype.toString(36)`
     * des navigateurs (algorithme de V8) : le serveur compare le jeton caractère pour caractère.
     */
    internal fun enBase36(valeur: Double): String {
        val chiffres = "0123456789abcdefghijklmnopqrstuvwxyz"
        val base = 36
        var entier = Math.floor(valeur)
        var fraction = valeur - entier
        var delta = maxOf(0.5 * (Math.nextUp(valeur) - valeur), Math.nextUp(0.0))
        val decimales = StringBuilder()
        if (fraction >= delta) {
            while (true) {
                fraction *= base
                delta *= base
                val chiffre = fraction.toInt()
                decimales.append(chiffres[chiffre])
                fraction -= chiffre
                if (fraction > 0.5 || (fraction == 0.5 && (chiffre and 1) == 1)) {
                    if (fraction + delta > 1) {
                        // Arrondi vers le haut, avec retenue.
                        while (true) {
                            if (decimales.isEmpty()) {
                                entier += 1
                                break
                            }
                            val dernier = chiffres.indexOf(decimales.last())
                            decimales.setLength(decimales.length - 1)
                            if (dernier + 1 < base) {
                                decimales.append(chiffres[dernier + 1])
                                break
                            }
                        }
                        break
                    }
                }
                if (fraction < delta) break
            }
        }
        val partieEntiere = StringBuilder()
        do {
            val reste = entier % base
            partieEntiere.insert(0, chiffres[reste.toInt()])
            entier = (entier - reste) / base
        } while (entier > 0)
        return if (decimales.isEmpty()) partieEntiere.toString() else "$partieEntiere.$decimales"
    }

    /**
     * Lit la notice d'un tweet : première photo, sinon vignette de la vidéo, sinon image de la
     * carte de lien — avec ses dimensions, pour écarter ce qui est trop petit.
     */
    fun analyserTweet(json: String): Apercu? {
        val racine = runCatching { Json.parseToJsonElement(json) as? JsonObject }.getOrNull() ?: return null
        fun JsonObject.texte(cle: String) = (this[cle] as? JsonPrimitive)?.contentOrNull
        fun JsonObject.entier(cle: String) = (this[cle] as? JsonPrimitive)?.intOrNull ?: 0
        fun JsonObject.objet(cle: String) = this[cle] as? JsonObject

        val auteur = racine.objet("user")?.texte("name")?.takeIf { it.isNotBlank() }
        val base = Apercu(titre = auteur?.let { "$it sur X" }, site = "X")

        (racine["mediaDetails"] as? JsonArray)?.forEach { element ->
            val media = element as? JsonObject ?: return@forEach
            val adresse = media.texte("media_url_https")?.takeIf { it.startsWith("https://") } ?: return@forEach
            val infos = media.objet("original_info")
            val largeur = infos?.entier("width") ?: 0
            val hauteur = infos?.entier("height") ?: 0
            if (infos != null && !assezGrande(largeur, hauteur)) return@forEach
            return base.copy(
                image = adresse,
                video = media.texte("type") != "photo",
                largeur = largeur.takeIf { it > 0 },
                hauteur = hauteur.takeIf { it > 0 }
            )
        }

        // Tweet avec un lien : l'image de sa carte, la plus grande disponible.
        val valeurs = racine.objet("card")?.objet("binding_values")
        if (valeurs != null) {
            val cles = listOf(
                "photo_image_full_size_original", "photo_image_full_size_large", "summary_photo_image_original",
                "summary_photo_image_large", "thumbnail_image_original", "thumbnail_image_large"
            )
            for (cle in cles) {
                val image = valeurs.objet(cle)?.objet("image_value") ?: continue
                val adresse = image.texte("url")?.takeIf { it.startsWith("https://") } ?: continue
                val largeur = image.entier("width")
                val hauteur = image.entier("height")
                if (!assezGrande(largeur, hauteur)) continue
                return base.copy(image = adresse, largeur = largeur, hauteur = hauteur)
            }
        }
        return base
    }

    /** Identifiant d'une vidéo YouTube, quelle que soit la forme du lien. */
    fun idYoutube(url: String): String? {
        val uri = runCatching { URI(url) }.getOrNull() ?: return null
        val hote = uri.host?.lowercase()?.removePrefix("www.")?.removePrefix("m.") ?: return null
        val candidat = when {
            hote == "youtu.be" -> uri.path?.trim('/')?.substringBefore('/')
            hote == "youtube.com" || hote == "music.youtube.com" -> when {
                uri.path == "/watch" -> uri.rawQuery?.split('&')
                    ?.firstOrNull { it.startsWith("v=") }?.removePrefix("v=")
                uri.path?.startsWith("/shorts/") == true -> uri.path.removePrefix("/shorts/").substringBefore('/')
                uri.path?.startsWith("/embed/") == true -> uri.path.removePrefix("/embed/").substringBefore('/')
                uri.path?.startsWith("/live/") == true -> uri.path.removePrefix("/live/").substringBefore('/')
                else -> null
            }

            else -> null
        }
        return candidat?.takeIf { Regex("[A-Za-z0-9_-]{11}").matches(it) }
    }

    private fun absolue(adresse: String, base: String): String? = runCatching {
        val resolue = URL(URL(base), adresse).toString()
        if (resolue.startsWith("https://") || resolue.startsWith("http://")) resolue else null
    }.getOrNull()

    /** `null` pour un code qui n'est celui d'aucun caractère : `Character.toChars` lèverait. */
    private fun caractere(code: Int?): String? =
        code?.takeIf(Character::isValidCodePoint)?.let { String(Character.toChars(it)) }

    private fun entites(texte: String): String = texte
        .replace(Regex("&#x([0-9a-fA-F]+);")) { m ->
            caractere(m.groupValues[1].toIntOrNull(16)) ?: m.value
        }
        .replace(Regex("&#(\\d+);")) { m ->
            caractere(m.groupValues[1].toIntOrNull()) ?: m.value
        }
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}
