package com.note36.app.web

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.io.IOException
import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.concurrent.ConcurrentLinkedDeque

/**
 * Une adresse à laquelle le pont répond, avec le nom de la liaison qui la porte.
 *
 * Le libellé compte autant que l'adresse : sur un téléphone en partage de connexion, trois
 * adresses coexistent et rien ne dit laquelle taper. « Bluetooth » ou « Câble USB » répond à la
 * question sans que l'utilisateur ait à connaître `bnep0` ou `rndis0`.
 */
data class AdressePont(val libelle: String, val adresse: String, val port: Int) {
    val url: String get() = "http://$adresse:$port"
}

/** Ce que l'écran des paramètres affiche du pont. */
data class EtatPont(
    val actif: Boolean = false,
    val adresses: List<AdressePont> = emptyList(),
    val port: Int = PORT,
    val code: String = "",
    val clients: Int = 0,
    val erreur: String? = null
) {
    /** Adresse principale : la première de la liste, déjà triée par ordre de préférence. */
    val url: String? get() = adresses.firstOrNull()?.url
}

/**
 * Port du pont de 36Note.
 *
 * **8037, et pas 8036** : 36Messages occupe déjà 8036 sur ce téléphone. Deux serveurs sur la même
 * prise, et le second échoue au démarrage — panne d'autant plus pénible qu'elle ne se produit que
 * chez qui utilise les deux applications.
 */
const val PORT = 8037

private const val TRACES_MAX = 20

/**
 * Le pont web, vu du reste de l'application.
 *
 * Objet unique parce qu'il n'y a qu'un port : deux serveurs sur 8037 se disputeraient la même
 * prise, et le second échouerait silencieusement. Le service au premier plan, l'écran des
 * réglages et le serveur lui-même partagent donc cet état.
 *
 * ## Ce que le pont ne fait pas, volontairement
 * - **Il ne démarre jamais tout seul.** Ni au démarrage du téléphone, ni à l'ouverture de
 *   l'application. Un serveur qui s'allume sans qu'on le sache est un serveur qu'on oublie
 *   allumé.
 * - **Il ne sort pas de la liaison locale.** Aucune redirection de port, aucun relais, aucun
 *   service distant : ce qui traverse le pont ne quitte pas le réseau où se trouvent les deux
 *   appareils.
 * - **Il ne survit pas à l'inactivité.** Trente minutes sans usage et il se coupe seul.
 * - **Il ne délivre jamais le contenu d'une note verrouillée**, et n'accepte aucun mot de passe :
 *   voir `WebApi`.
 */
object WebBridge {

    private val _etat = MutableStateFlow(EtatPont())
    val etat: StateFlow<EtatPont> = _etat.asStateFlow()

    val appairage = Pairing()

    /**
     * Vingt dernières requêtes servies.
     *
     * Rien n'est écrit sur le disque, et le journal disparaît avec le pont. Il existe pour une
     * seule question, celle qui coupe un problème en deux : la requête est-elle seulement
     * arrivée jusqu'au téléphone ?
     */
    private val traces = ConcurrentLinkedDeque<Trace>()

    fun traces(): List<Trace> = traces.toList().asReversed()

    private fun consigner(trace: Trace) {
        traces.addLast(trace)
        while (traces.size > TRACES_MAX) traces.pollFirst()
    }

    @Volatile
    private var serveur: HttpServer? = null

    @Volatile
    private var demarreA = 0L

    val estActif: Boolean get() = serveur?.estActif == true

    fun demarrer(context: Context): Boolean {
        if (estActif) return true
        val app = context.applicationContext
        val routeur = WebRouter(app, appairage)
        return try {
            traces.clear()
            val serveurLocal = HttpServer(
                PORT,
                journal = ::consigner,
                grosCorpsSync = routeur::grosCorpsSyncAdmis,
                grosCorpsImage = routeur::grosCorpsImageAdmis
            ) { routeur.traiter(it) }
            serveurLocal.start()
            serveur = serveurLocal
            demarreA = System.currentTimeMillis()
            appairage.reinitialiserCompteurs()
            appairage.surChangementDeCode = { publier(app, erreur = null) }
            appairage.regenererCode()
            publier(app, erreur = null)
            true
        } catch (e: IOException) {
            // Port déjà pris : le dire plutôt que de laisser un interrupteur qui ne fait rien.
            serveur = null
            publier(app, erreur = "Le port $PORT est déjà utilisé sur ce téléphone")
            false
        } catch (e: Exception) {
            serveur = null
            publier(app, erreur = "Démarrage impossible : ${e.javaClass.simpleName}")
            false
        }
    }

    /** [erreur] : pourquoi le pont s'est arrêté, si ce n'est pas l'utilisateur qui l'a coupé. */
    fun arreter(context: Context, erreur: String? = null) {
        serveur?.stop()
        serveur = null
        demarreA = 0L
        appairage.surChangementDeCode = null
        // Les jetons meurent avec le pont : un PC ne garde aucun accès après la coupure.
        appairage.toutRevoquer()
        publier(context.applicationContext, erreur)
    }

    /** Rafraîchit l'état publié (adresses, nombre de clients). */
    fun publier(context: Context, erreur: String?) {
        _etat.value = EtatPont(
            actif = estActif,
            adresses = if (estActif) adressesLocales() else emptyList(),
            port = PORT,
            code = appairage.code,
            clients = appairage.nombreClients,
            erreur = erreur
        )
    }

    /**
     * Inactivité, en millisecondes.
     *
     * Comptée depuis le dernier usage par un navigateur (une page qui sonde sans personne devant ne
     * compte pas) **ou** depuis l'allumage si aucun navigateur ne s'est
     * jamais connecté : sans ce second cas, un pont ouvert par erreur et jamais utilisé serait
     * précisément celui qui resterait ouvert toute la nuit.
     */
    fun inactiviteMs(): Long {
        val reference = maxOf(appairage.derniereActivite(), demarreA)
        if (reference == 0L) return 0L
        return System.currentTimeMillis() - reference
    }

    /**
     * Toutes les adresses IPv4 auxquelles le pont répond, la plus probable en premier.
     *
     * ## Pourquoi parcourir les interfaces plutôt qu'interroger le réseau actif
     * 36Messages demandait son adresse au réseau *actif* (`ConnectivityManager.activeNetwork`).
     * C'est suffisant tant qu'on ne vise que le Wi-Fi, et c'est **exactement ce qui empêche**
     * d'atteindre le téléphone par un câble USB ou par Bluetooth : le partage de connexion crée
     * une interface (`rndis0`, `bnep0`) qui n'est pas le réseau actif — celui-ci reste le Wi-Fi
     * ou les données mobiles. L'adresse du partage n'apparaissait donc nulle part, et le pont
     * semblait injoignable alors qu'il écoutait déjà sur toutes les interfaces.
     *
     * Le serveur, lui, n'a jamais eu besoin de changer : `ServerSocket` lié sans adresse écoute
     * sur toutes. Il ne manquait que de savoir quoi taper dans le navigateur.
     *
     * L'IPv6 est écartée : c'est une adresse à recopier à la main, elle doit rester courte.
     */
    fun adressesLocales(): List<AdressePont> = try {
        NetworkInterface.getNetworkInterfaces()
            .asSequence()
            .filter { runCatching { it.isUp && !it.isLoopback }.getOrDefault(false) }
            .flatMap { interfaceReseau ->
                interfaceReseau.inetAddresses.asSequence()
                    .filterIsInstance<Inet4Address>()
                    .filter { !it.isLoopbackAddress && !it.isLinkLocalAddress }
                    .mapNotNull { adresse ->
                        adresse.hostAddress?.let {
                            AdressePont(libelle(interfaceReseau.name), it, PORT)
                        }
                    }
            }
            .distinctBy { it.adresse }
            .sortedBy { rang(it.libelle) }
            .toList()
    } catch (e: Exception) {
        emptyList()
    }

    /**
     * Nom lisible d'une interface réseau.
     *
     * Les noms varient d'un constructeur à l'autre — `rmnet_data0`, `swlan0`, `ap0` — d'où des
     * préfixes plutôt que des égalités, et un repli qui affiche le nom brut : mieux vaut
     * « bnep1 » qu'une adresse sans étiquette.
     */
    internal fun libelle(nom: String): String = when {
        nom.startsWith("wlan") -> "Wi-Fi"
        nom.startsWith("eth") -> "Ethernet"
        // Partage de connexion par câble : le nom dépend du pilote utilisé par le téléphone.
        nom.startsWith("rndis") || nom.startsWith("usb") || nom.startsWith("ncm") -> "Câble USB"
        // Réseau personnel Bluetooth (PAN). C'est la seule façon dont un navigateur peut
        // atteindre le téléphone par Bluetooth : il lui faut une adresse IP.
        nom.startsWith("bnep") || nom.startsWith("bt-pan") -> "Bluetooth"
        // Point d'accès Wi-Fi du téléphone.
        nom.startsWith("ap") || nom.startsWith("swlan") -> "Point d'accès Wi-Fi"
        nom.startsWith("rmnet") || nom.startsWith("ccmni") -> "Données mobiles"
        else -> nom
    }

    /**
     * Ordre d'affichage.
     *
     * Les liaisons point à point passent devant : elles ne traversent aucun réseau partagé, donc
     * personne d'autre ne peut lire ce qui y circule. C'est la réponse à « comment y accéder
     * depuis un PC d'entreprise sans être sur le même Wi-Fi » — et c'est aussi la plus sûre.
     * Les données mobiles finissent dernières : cette adresse est attribuée par l'opérateur et
     * n'est presque jamais joignable depuis un PC.
     */
    internal fun rang(libelle: String): Int = when (libelle) {
        "Câble USB" -> 0
        "Bluetooth" -> 1
        "Wi-Fi" -> 2
        "Ethernet" -> 3
        "Point d'accès Wi-Fi" -> 4
        "Données mobiles" -> 9
        else -> 5
    }
}
