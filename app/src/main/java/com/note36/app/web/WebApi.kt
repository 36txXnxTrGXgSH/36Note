package com.note36.app.web

import android.content.Context
import com.note36.app.Note36App
import com.note36.app.data.Attribut
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.NoteAccess
import com.note36.app.data.NotesRepository
import com.note36.app.data.PageWord
import com.note36.app.data.StyleSpan
import com.note36.app.data.Suppressions
import com.note36.app.data.TITRE_MAX
import com.note36.app.data.TableData
import com.note36.app.data.TextStyles
import com.note36.app.data.debut
import com.note36.app.data.idsDesImages
import com.note36.app.data.exchange.Exporter
import com.note36.app.ui.theme.Palette
import kotlinx.serialization.builtins.ListSerializer
import org.json.JSONArray
import org.json.JSONObject
import java.text.Normalizer

/**
 * Les points d'entrée du pont, et **la seule frontière entre le navigateur et les notes**.
 *
 * ## Ce que le navigateur ne peut pas faire, par construction
 * Aucun de ces trois pouvoirs n'est exposé, et ce n'est pas un oubli :
 *
 * 1. **Poser, retirer ou saisir un mot de passe.** Le lien avec le PC n'est pas chiffré ; un mot
 *    de passe qui y circulerait serait lisible par toute machine du réseau, et le pont
 *    deviendrait un second guichet où deviner celui d'un coffre. La protection d'un élément se
 *    règle sur le téléphone, jamais d'ailleurs.
 * 2. **Lire une note verrouillée.** Le contenu ne quitte le téléphone que si la clé est déjà en
 *    mémoire, c'est-à-dire si l'élément a été ouvert sur le téléphone. Sinon : 423, avec le titre
 *    et rien d'autre. Reverrouiller sur le téléphone retire la note du navigateur à l'instant.
 * 3. **Supprimer toute la base, importer une sauvegarde, changer un réglage.** Un code à six
 *    chiffres deviné ne doit pas pouvoir tout effacer. Ces actions restent sur le téléphone.
 *
 * ## Tout passe par le dépôt et [NoteAccess]
 * Jamais par le fichier JSON directement. C'est ce qui garantit qu'une note écrite depuis le PC
 * est chiffrée si elle est protégée, que l'écran du téléphone la voit changer aussitôt, et que
 * les deux côtés partagent le même contenu déchiffré.
 */
class WebApi(context: Context) {

    private val app = context.applicationContext as Note36App
    private val repo: NotesRepository = app.repository
    private val access: NoteAccess = app.access
    private val settings = app.settings
    private val json = repo.json
    private val blockListSerializer = ListSerializer(Block.serializer())

    /**
     * Images de cellule que la page a retirées d'une note pendant que le pont tourne, par note :
     * la référence **du téléphone** (clé comprise). La croix de la page est annulable par Ctrl+Z,
     * mais l'enregistrement automatique (0,9 s) est déjà passé : sans cette mémoire, l'image rendue
     * par l'annulation serait refusée comme inconnue (`imagesDeCellulesConnues`) et sa lecture
     * répondrait 404. Seules des images que cette note portait reviennent ainsi, avec leur propre
     * référence ; rien n'est écrit sur le disque, et le fichier, que le pont n'efface jamais, est
     * toujours là. Bornée ([RETIREES_MAX] par note).
     */
    private val retireesParLaPage = mutableMapOf<String, LinkedHashMap<String, ImageRef>>()

    private fun retirees(noteId: String): Map<String, ImageRef> =
        synchronized(retireesParLaPage) { retireesParLaPage[noteId]?.toMap().orEmpty() }

    /** Retient les images de cellule de [avant] absentes de [apres] ; oublie celles revenues. */
    private fun suivreRetirees(noteId: String, avant: List<Block>, apres: List<Block>) {
        val gardees = apres.flatMap { it.images }.map { it.id }.toSet()
        val parties = avant.flatMap { it.table?.toutesLesImages().orEmpty() }.filter { it.id !in gardees }
        synchronized(retireesParLaPage) {
            val memoire = retireesParLaPage[noteId]
            if (memoire == null && parties.isEmpty()) return
            val m = memoire ?: LinkedHashMap<String, ImageRef>().also { retireesParLaPage[noteId] = it }
            gardees.forEach { m.remove(it) }
            parties.forEach { m.remove(it.id); m[it.id] = it }
            while (m.size > RETIREES_MAX) m.remove(m.keys.first())
            if (m.isEmpty()) retireesParLaPage.remove(noteId)
        }
    }

    fun traiter(requete: HttpRequest): HttpResponse = when (requete.path) {
        "/api/etat" -> etat()
        "/api/arbre" -> arbre()
        "/api/rechercher" -> if (requete.method == "GET") rechercher(requete) else HttpResponse.erreur(405, "Méthode refusée")
        "/api/note" -> when (requete.method) {
            "GET" -> lireNote(requete)
            "POST" -> ecrireNote(requete)
            else -> HttpResponse.erreur(405, "Méthode refusée")
        }
        "/api/markdown" -> markdown(requete)
        "/api/image" -> when (requete.method) {
            "GET" -> image(requete)
            "POST" -> ecriture(requete, longue = true) { ajouterImage(it) }
            else -> HttpResponse.erreur(405, "Méthode refusée")
        }
        "/api/style" -> ecriture(requete) { style(it) }
        "/api/image-taille" -> ecriture(requete) { taillerImage(it) }
        "/api/tableau" -> ecriture(requete) { modifierTableau(it) }
        "/api/coller" -> ecriture(requete) { coller(it) }
        "/api/image-pivoter" -> ecriture(requete, longue = true) { pivoterImage(it) }
        "/api/creer" -> ecriture(requete, cumulable = true) { creer(it) }
        "/api/renommer" -> ecriture(requete) { renommer(it) }
        "/api/couleur" -> ecriture(requete) { couleur(it) }
        "/api/epingler" -> ecriture(requete) { epingler(it) }
        "/api/deplacer" -> ecriture(requete) { deplacer(it) }
        "/api/supprimer" -> ecriture(requete) { supprimer(it) }
        "/api/ajouter" -> ecriture(requete, cumulable = true) { ajouter(it) }
        "/api/remplacer" -> ecriture(requete) { remplacer(it) }
        else -> HttpResponse.erreur(404, "Point d'entrée inconnu")
    }

    // ---------------------------------------------------------------- lecture

    /**
     * L'état du pont. `api` est la version de l'API d'automatisation (`docs/API-AUTOMATISATION.md`) :
     * toute modification **incompatible** d'une adresse existante l'incrémente ; un ajout (adresse,
     * champ facultatif, champ de réponse) ne la change pas.
     */
    private fun etat(): HttpResponse {
        val items = repo.items.value
        return HttpResponse.json(
            JSONObject()
                .put("api", VERSION_API)
                .put("nomAppareil", nomAppareil())
                .put("dossiers", items.count { it.isFolder })
                .put("notes", items.count { it.isNote })
                .put("modifiable", settings.webEdit.value)
                .put("verrouilles", items.count { access.isLocked(it) })
                .toString()
        )
    }

    /**
     * L'arborescence entière, **sans aucun contenu**.
     *
     * Envoyer les blocs de toutes les notes d'un coup serait plus simple pour la page, et
     * enverrait sur le réseau le texte de notes que personne n'a demandé à ouvrir. Le contenu ne
     * part qu'à l'ouverture d'une note précise.
     *
     * Ce qui vit **à l'intérieur** d'un coffre fermé n'est pas listé du tout : sur le téléphone,
     * il faut ouvrir le dossier protégé pour voir ce qu'il contient, et le pont doit en dire
     * exactement autant. Un titre est déjà une information — « Codes de la banque » se passe de
     * son contenu.
     */
    private fun arbre(): HttpResponse {
        val items = repo.items.value
        val enfants = items.groupBy { it.parentId }
        val tableau = JSONArray()
        items.filter { visible(it) }.forEach { item ->
            val contenu = enfants[item.id].orEmpty()
            tableau.put(
                JSONObject()
                    .put("id", item.id)
                    .put("parent", item.parentId ?: JSONObject.NULL)
                    .put("type", if (item.isFolder) "dossier" else "note")
                    .put("titre", item.title)
                    .put("couleur", item.colorIndex)
                    .put("epingle", item.pinned)
                    .put("position", item.position)
                    .put("modifie", item.lastActivity)
                    .put("expire", item.expiresAt ?: JSONObject.NULL)
                    .put("protege", item.isProtected)
                    // Deux drapeaux et non un : « protégé » colore le cadenas, « verrouillé »
                    // dit s'il est ouvert. Une note protégée mais déverrouillée sur le téléphone
                    // se lit depuis le PC ; c'est toute la règle, et la page doit pouvoir
                    // l'expliquer plutôt que d'afficher une erreur au clic.
                    .put("verrouille", access.isLocked(item))
                    .put("dossiers", contenu.count { it.isFolder })
                    .put("notes", contenu.count { it.isNote })
            )
        }
        return HttpResponse.json(JSONObject().put("items", tableau).toString())
    }

    /**
     * L'élément peut-il seulement être **nommé** au navigateur ?
     *
     * Un élément qui porte lui-même le mot de passe reste visible, cadenassé : c'est ainsi qu'il
     * apparaît sur le téléphone, dans son dossier parent. Ce qu'il **contient**, en revanche,
     * disparaît tant qu'il est fermé — sinon le pont en dirait plus que l'application.
     */
    private fun visible(item: Item): Boolean {
        val proprietaire = item.lockOwnerId ?: return true
        return proprietaire == item.id || !access.isLocked(item)
    }

    /**
     * Le nom du téléphone, tel que l'utilisateur l'a réglé (Paramètres → À propos), sinon fabricant
     * et modèle. Purement indicatif : il sert au connecteur IA à dire de quel appareil il parle.
     */
    private fun nomAppareil(): String {
        val regle = try {
            android.provider.Settings.Global.getString(app.contentResolver, "device_name")
        } catch (e: Exception) {
            null
        }
        return regle?.takeIf { it.isNotBlank() }?.let(::nettoyerTitre)
            ?: nettoyerTitre("${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}")
    }

    /**
     * Recherche dans les titres et le contenu des notes (API d'automatisation, FR-087).
     *
     * Mêmes règles de visibilité que [arbre] : rien de ce qui vit dans un coffre fermé n'est
     * examiné, pas même son titre. Un élément protégé, ou rangé sous un dossier protégé, n'est
     * cherché que par son titre, **même ouvert sur le téléphone** (FR-114) : son contenu n'est
     * ni lu ni cité, aucun extrait ne quitte le téléphone (le connecteur IA les écarterait de
     * toute façon, moindre privilège). Comparaison sans majuscules ni accents ; extrait d'au plus
     * [EXTRAIT_MAX] caractères autour de la première occurrence dans le contenu. Les notes dont
     * le titre correspond viennent d'abord, puis les plus riches en occurrences.
     */
    private fun rechercher(requete: HttpRequest): HttpResponse {
        val texte = requete.query["texte"].orEmpty().trim()
        if (texte.isEmpty()) return HttpResponse.erreur(400, "Texte recherché vide")
        if (texte.length > RECHERCHE_MAX) return HttpResponse.erreur(413, "Texte recherché trop long")
        val limite = (requete.query["limite"]?.toIntOrNull() ?: LIMITE_PAR_DEFAUT).coerceIn(1, LIMITE_MAX)
        val cherche = plier(texte).first
        if (cherche.isEmpty()) return HttpResponse.erreur(400, "Texte recherché vide")

        class Trouve(val item: Item, val dansTitre: Boolean, val occurrences: Int, val extrait: String?)

        val items = repo.items.value
        val parId = items.associateBy { it.id }
        val trouves = items.filter { it.isNote && visible(it) }.mapNotNull { item ->
            val dansTitre = plier(item.title).first.contains(cherche)
            // Protégé (ou sous un dossier protégé) : le titre seul, même ouvert (FR-114).
            val textes = if (protegeOuDansUnCoffre(item, parId)) emptyList()
            else access.blocksOf(item).orEmpty().flatMap { bloc ->
                listOf(bloc.text) + bloc.table?.rows?.flatten().orEmpty()
            }
            var occurrences = 0
            var extrait: String? = null
            textes.filter { it.isNotEmpty() }.forEach { brut ->
                val (plie, positions) = plier(brut)
                var i = plie.indexOf(cherche)
                while (i >= 0) {
                    if (extrait == null) extrait = extraitAutour(brut, positions[i], positions[i + cherche.length - 1] + 1)
                    occurrences++
                    i = plie.indexOf(cherche, i + cherche.length)
                }
            }
            if (!dansTitre && occurrences == 0) null else Trouve(item, dansTitre, occurrences, extrait)
        }.sortedWith(
            compareByDescending<Trouve> { it.dansTitre }
                .thenByDescending { it.occurrences }
                .thenByDescending { it.item.updatedAt }
        )
        val resultats = JSONArray()
        trouves.take(limite).forEach { t ->
            resultats.put(
                JSONObject()
                    .put("id", t.item.id)
                    .put("titre", t.item.title)
                    .put("parent", t.item.parentId ?: JSONObject.NULL)
                    .put("dansTitre", t.dansTitre)
                    .put("occurrences", t.occurrences)
                    .put("extrait", t.extrait ?: JSONObject.NULL)
            )
        }
        return HttpResponse.json(
            JSONObject().put("total", trouves.size).put("resultats", resultats).toString()
        )
    }

    /**
     * L'élément est-il protégé, lui ou l'un de ses dossiers parents ? Ouvert ou non sur le
     * téléphone. `lockOwnerId` suffit d'ordinaire (le contenu d'un coffre le porte), la remontée
     * des parents couvre un élément rangé là sans lui ; un cycle de parents s'arrête.
     */
    private fun protegeOuDansUnCoffre(item: Item, parId: Map<String, Item>): Boolean {
        var courant: Item? = item
        val vus = HashSet<String>()
        while (courant != null && vus.add(courant.id)) {
            if (courant.isProtected) return true
            courant = courant.parentId?.let(parId::get)
        }
        return false
    }

    /**
     * Le texte plié (minuscules, sans accents) et, pour chaque caractère plié, sa position dans
     * le texte d'origine : un caractère peut en donner zéro (accent combinant) ou plusieurs.
     */
    private fun plier(texte: String): Pair<String, IntArray> {
        val plie = StringBuilder(texte.length)
        val positions = ArrayList<Int>(texte.length)
        texte.forEachIndexed { i, c ->
            val morceau = if (c.code < 128) c.lowercaseChar().toString()
            else Normalizer.normalize(c.toString(), Normalizer.Form.NFD).replace(MARQUES, "").lowercase()
            morceau.forEach {
                plie.append(it)
                positions.add(i)
            }
        }
        return plie.toString() to positions.toIntArray()
    }

    /** Au plus [EXTRAIT_MAX] caractères autour de `[debut, fin)`, sur une seule ligne. */
    private fun extraitAutour(texte: String, debut: Int, fin: Int): String {
        val place = EXTRAIT_MAX - 2 // de quoi poser « … » de part et d'autre
        val avant = ((place - (fin - debut)) / 2).coerceAtLeast(0)
        val de = (debut - avant).coerceAtLeast(0)
        val a = minOf(texte.length, de + place)
        val coeur = texte.substring(de, a).replace('\n', ' ').replace('\t', ' ')
        return (if (de > 0) "…" else "") + coeur + (if (a < texte.length) "…" else "")
    }

    private fun lireNote(requete: HttpRequest): HttpResponse {
        val item = repo.find(requete.query["id"]) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (!item.isNote) return HttpResponse.erreur(400, "Cet élément est un dossier")
        val blocs = access.blocksOf(item)
            ?: return HttpResponse.erreur(
                423,
                "Note protégée : ouvrez-la sur le téléphone pour la rendre lisible ici"
            )
        val corps = JSONObject()
            .put("id", item.id)
            .put("titre", item.title)
            .put("couleur", item.colorIndex)
            .put("protege", item.isProtected)
            .put("modifiable", settings.webEdit.value)
            .put("modifie", item.updatedAt)
            .put("blocs", JSONArray(json.encodeToString(blockListSerializer, blocs)))
        return HttpResponse.json(corps.toString())
    }

    /** Export Markdown d'une note ou d'un dossier, à recopier depuis le navigateur. */
    private fun markdown(requete: HttpRequest): HttpResponse {
        val item = repo.find(requete.query["id"]) ?: return HttpResponse.erreur(404, "Élément introuvable")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Élément verrouillé")
        val texte = if (item.isFolder) {
            Exporter.folderToMarkdown(item, repo.items.value) { access.blocksOf(it) }
        } else {
            Exporter.noteToMarkdown(item, access.blocksOf(item).orEmpty())
        }
        return HttpResponse.json(JSONObject().put("markdown", texte).toString())
    }

    /**
     * Les octets d'une image, déchiffrés.
     *
     * ## Les mêmes gardes que pour le texte, et une raison de plus d'y tenir
     * Une image est un contenu comme un autre : une note verrouillée n'en livre aucune. La clé
     * de l'image vit d'ailleurs **dans le bloc**, donc dans le contenu chiffré — sans la clé du
     * coffre, `blocksOf` renvoie `null` et il n'y a même rien à refuser explicitement.
     *
     * Le type de contenu est imposé par nous (`image/jpeg`), jamais recopié depuis le fichier :
     * une valeur venue des données et écrite dans un en-tête est la recette classique d'une
     * injection d'en-tête.
     */
    private fun image(requete: HttpRequest): HttpResponse {
        if (requete.method != "GET") return HttpResponse.erreur(405, "Méthode refusée")
        val item = repo.find(requete.query["note"]) ?: return HttpResponse.erreur(404, "Note introuvable")
        val blocs = access.blocksOf(item)
            ?: return HttpResponse.erreur(423, "Note protégée : ouvrez-la sur le téléphone")

        val bloc = blocs.firstOrNull { it.id == requete.query["bloc"] }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        // `image` : une image de cellule de ce tableau (1.27, D-064) ; sinon l'image du bloc.
        val voulue = requete.query["image"]?.takeIf { it.isNotEmpty() }
        val reference = if (voulue != null) {
            // Une image retirée par la page puis rendue par son annulation, pas encore réenregistrée.
            bloc.images.firstOrNull { it.id == voulue }
                ?: retirees(item.id)[voulue]?.takeIf { bloc.table != null }
                ?: return HttpResponse.erreur(404, "Image introuvable dans ce bloc")
        } else {
            bloc.image ?: return HttpResponse.erreur(404, "Ce bloc n'est pas une image")
        }
        val octets = ImageStore.lire(app, reference)
            ?: return HttpResponse.erreur(404, "Image introuvable sur le téléphone")

        // Le type réel du fichier : l'original est gardé depuis la 1.24 (PNG, WEBP, GIF ou JPEG).
        return HttpResponse.binaire(octets, ImageStore.typeConserve(octets) ?: "image/jpeg")
    }

    /**
     * Ajoute une image envoyée depuis le navigateur.
     *
     * ## Pourquoi du base64 dans du JSON, et pas un envoi multipart
     * Analyser un corps `multipart/form-data` demanderait un découpeur de frontières dans notre
     * serveur écrit à la main — du code d'analyse nourri directement par le réseau, c'est-à-dire
     * exactement le genre de surface qu'on a évité en n'embarquant pas de bibliothèque HTTP. Le
     * base64 passe par le chemin JSON déjà en place, qui est aussi celui qui exige
     * `application/json` et referme la porte aux formulaires d'un site tiers.
     *
     * La page envoie le fichier **d'origine** (1.24), à sa résolution ; elle ne le réencode que
     * s'il dépasse `ImageStore.OCTETS_MAX` ou si le format n'est pas affichable tel quel. Le
     * plafond de corps de requête est relevé pour cette seule adresse (`HttpServer`).
     *
     * Les octets reçus repassent par `ImageStore`, qui vérifie la signature et fait lire les
     * dimensions au décodeur : ce qui arrive du réseau n'est pas une image tant qu'il ne l'a pas
     * reconnue.
     */
    private fun ajouterImage(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (!item.isNote) return HttpResponse.erreur(400, "Cet élément est un dossier")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")
        // Vérifié AVANT de poser le fichier : une requête refusée ne laisse aucun fichier orphelin.
        refusDePlace(blocs, corps)?.let { return it }

        val octets = try {
            android.util.Base64.decode(corps.optString("donnees"), android.util.Base64.DEFAULT)
        } catch (e: Exception) {
            return HttpResponse.erreur(400, "Image illisible")
        }
        if (octets.isEmpty()) return HttpResponse.erreur(400, "Image vide")

        val reference = ImageStore.enregistrerOctets(app, octets)
            ?: return HttpResponse.erreur(400, "Format d'image non reconnu")

        /*
         * La note est relue ici : préparer une grande photo prend du temps, et ce qui a été écrit
         * entre-temps (une phrase tapée dans la page, une autre machine) serait effacé par les
         * blocs lus plus haut.
         */
        val reponse = synchronized(verrouEcritures) { poserImage(item.id, reference, corps) }
        if (reponse.status != 200) ImageStore.effacer(app, listOf(reference.id))
        return reponse
    }

    /** `null` si l'image demandée par [corps] a sa place dans [blocs], sinon le refus à renvoyer. */
    private fun refusDePlace(blocs: List<Block>, corps: JSONObject): HttpResponse? {
        if (blocs.sumOf { it.images.size } >= BLOCS_MAX) return HttpResponse.erreur(413, "Trop d'images dans cette note")
        if (!dansCellule(corps)) {
            return if (blocs.size >= BLOCS_MAX) HttpResponse.erreur(413, "Trop de blocs dans cette note") else null
        }
        val vise = blocs.firstOrNull { it.id == corps.optString("bloc") }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        val table = vise.table ?: return HttpResponse.erreur(400, "Ce bloc n'est pas un tableau")
        val l = corps.optInt("ligne", -1)
        val c = corps.optInt("colonne", -1)
        return when {
            l !in 0 until table.rowCount || c !in 0 until (table.rows.getOrNull(l)?.size ?: 0) ->
                HttpResponse.erreur(400, "Cellule hors du tableau")
            table.imagesAt(l, c).size >= IMAGES_PAR_CELLULE_MAX ->
                HttpResponse.erreur(413, "Trop d'images dans cette cellule")
            else -> null
        }
    }

    /** Image de cellule (1.27, D-064) : `bloc` (un tableau), `ligne`, `colonne`. */
    private fun dansCellule(corps: JSONObject) = corps.has("ligne") || corps.has("colonne")

    /** Le fichier est posé : la référence rejoint la note telle qu'elle est maintenant. */
    private fun poserImage(noteId: String, reference: ImageRef, corps: JSONObject): HttpResponse {
        val blocs = repo.find(noteId)?.let { access.blocksOf(it) }
            ?: return HttpResponse.erreur(423, "Note verrouillée ou supprimée")
        refusDePlace(blocs, corps)?.let { return it }
        val reponse = JSONObject().put("ok", true)
        if (dansCellule(corps)) {
            val bloc = corps.optString("bloc")
            val l = corps.optInt("ligne")
            val c = corps.optInt("colonne")
            poser(noteId, blocs.map { if (it.id == bloc) it.copy(table = it.table!!.ajouterImage(l, c, reference)) else it })
                ?.let { return it }
            reponse.put("bloc", bloc).put("image", reference.id).put("ligne", l).put("colonne", c)
        } else {
            val bloc = Block(type = BlockType.IMAGE, image = reference, text = nettoyerTitre(corps.optString("legende")))
            poser(noteId, blocs + bloc)?.let { return it }
            reponse.put("bloc", bloc.id)
        }
        // La date renvoyée évite le 409 au prochain enregistrement de la page.
        return HttpResponse.json(reponse.put("modifie", repo.find(noteId)?.updatedAt ?: 0L).toString())
    }

    /**
     * Ajoute, insère ou supprime une ligne ou une colonne d'un tableau.
     *
     * ## Pourquoi la structure passe par le téléphone
     * Les mises en forme d'un tableau sont indexées « ligne:colonne ». Insérer une ligne dans la
     * page sans décaler ces clés laisserait chaque couleur sur la cellule d'au-dessus — et la
     * page n'a aucune raison de connaître cette règle. `TableData.insertRow` et consorts la
     * connaissent déjà, et l'éditeur du téléphone s'en sert : la page demande l'opération, le
     * téléphone l'applique.
     *
     * La réponse porte la nouvelle date de modification, sans quoi l'enregistrement suivant de
     * la page serait refusé en 409 — le piège déjà payé avec le redimensionnement d'image.
     */
    private fun modifierTableau(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")

        val blocId = corps.optString("bloc")
        val vise = blocs.firstOrNull { it.id == blocId }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        val table = vise.table ?: return HttpResponse.erreur(400, "Ce bloc n'est pas un tableau")

        val index = corps.optInt("index", -1)
        val lignesValides = 0 until table.rowCount
        val colonnesValides = 0 until table.colCount

        val nouvelle = when (corps.optString("operation")) {
            "ajouterLigne" -> table.addRow()
            "ajouterColonne" -> table.addColumn()
            "insererLigne" -> {
                // Insérer « en dessous de la dernière ligne » vaut rowCount : c'est permis.
                if (index !in 0..table.rowCount) return HttpResponse.erreur(400, "Ligne hors du tableau")
                if (!table.peutInsererAuDessus(index)) {
                    return HttpResponse.erreur(400, "Impossible d'insérer au-dessus de la ligne de titres")
                }
                table.insertRow(index)
            }

            "insererColonne" -> {
                if (index !in 0..table.colCount) return HttpResponse.erreur(400, "Colonne hors du tableau")
                table.insertColumn(index)
            }

            "supprimerLigne" -> {
                if (index !in lignesValides) return HttpResponse.erreur(400, "Ligne hors du tableau")
                table.removeRow(index)
            }

            "supprimerColonne" -> {
                if (index !in colonnesValides) return HttpResponse.erreur(400, "Colonne hors du tableau")
                table.removeColumn(index)
            }

            else -> return HttpResponse.erreur(400, "Opération inconnue")
        }

        if (nouvelle.rowCount > LIGNES_MAX) return HttpResponse.erreur(413, "Tableau trop haut")
        if (nouvelle.colCount > COLONNES_MAX) return HttpResponse.erreur(413, "Tableau trop large")

        poser(item.id, blocs.map { if (it.id == blocId) it.copy(table = nouvelle) else it })?.let { return it }
        return HttpResponse.json(
            JSONObject()
                .put("ok", true)
                .put("lignes", nouvelle.rowCount)
                .put("colonnes", nouvelle.colCount)
                .put("modifie", repo.find(item.id)?.updatedAt ?: 0L)
                .toString()
        )
    }

    /**
     * Change la largeur d'affichage d'une image.
     *
     * Séparé de l'enregistrement de la note : la poignée de redimensionnement produit une rafale
     * de valeurs pendant le glissement, et réécrire toute la note à chaque pixel rechiffrerait
     * un coffre des dizaines de fois par seconde. La page n'appelle donc ceci qu'au relâchement.
     */
    private fun taillerImage(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")

        val blocId = corps.optString("bloc")
        val vise = blocs.firstOrNull { it.id == blocId }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        // Largeur propre au navigateur (1.22), en pixels CSS ; 0 = automatique. Celle du téléphone
        // n'est pas touchée : chaque écran garde la sienne.
        val largeurPc = corps.optInt("largeurPc", 0).let { if (it > 0) it.coerceIn(LARGEUR_PC_MIN, ImageRef.LARGEUR_PC_MAX) else 0 }
        // `image` : une image de cellule de ce tableau (1.27, D-064).
        val voulue = corps.optString("image").takeIf { it.isNotEmpty() }
        val nouveaux = if (voulue != null) {
            val table = vise.table ?: return HttpResponse.erreur(400, "Ce bloc n'est pas un tableau")
            if (table.trouverImage(voulue) == null) return HttpResponse.erreur(404, "Image introuvable dans ce tableau")
            blocs.map { if (it.id == blocId) it.copy(table = table.modifierImage(voulue) { i -> i.copy(largeurPc = largeurPc) }) else it }
        } else {
            val reference = vise.image ?: return HttpResponse.erreur(400, "Ce bloc n'est pas une image")
            blocs.map { if (it.id == blocId) it.copy(image = reference.copy(largeurPc = largeurPc)) else it }
        }
        poser(item.id, nouveaux)?.let { return it }
        /*
         * La nouvelle date de modification est renvoyée, et ce n'est pas un détail.
         *
         * Le contrôle de concurrence de `/api/note` compare la date que la page avait à
         * l'ouverture avec celle du téléphone. Redimensionner une image modifie la note : sans
         * cette date en retour, la page garde l'ancienne et son enregistrement suivant est
         * refusé en 409 — « cette note a été modifiée sur le téléphone », alors que c'est elle
         * qui vient de la modifier. Le test navigateur a attrapé exactement cela.
         *
         * `avant` est la version que cette opération a trouvée. La page ne relit pas la note : si
         * ce n'est pas celle qu'elle connaît, adopter la nouvelle date lui ferait croire qu'elle a
         * vu ce qui a été écrit ailleurs, et son enregistrement suivant l'effacerait.
         */
        return HttpResponse.json(
            JSONObject()
                .put("ok", true)
                .put("largeurPc", largeurPc)
                .put("avant", item.updatedAt)
                .put("modifie", repo.find(item.id)?.updatedAt ?: 0L)
                .toString()
        )
    }

    /**
     * Applique une couleur ou une taille à une portion de texte, depuis le navigateur.
     *
     * ## Le calcul reste en Kotlin, et ce n'est pas un détail
     * Découper les portions existantes, insérer la nouvelle, refusionner ce qui se touche : cette
     * algèbre est déjà écrite, testée, et partagée par l'éditeur du téléphone et le widget
     * (`TextStyles`). La réécrire en JavaScript aurait donné deux implémentations d'une même
     * règle, qui divergent au premier cas limite — et un désaccord sur les bornes d'une portion
     * se traduit par une couleur posée sur les mauvais caractères.
     *
     * Le navigateur envoie donc seulement **ce qu'il sait** : quel bloc, quelle sélection, quelle
     * couleur. `TextStyles.cible` décide ensuite de la portion visée, avec exactement les mêmes
     * règles que sur le téléphone — sélection explicite, ou bloc entier à l'application, ou
     * portion sous le curseur à l'effacement.
     */
    private fun style(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")

        val blocId = corps.optString("bloc")
        val vise = blocs.firstOrNull { it.id == blocId }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        if (vise.type == BlockType.IMAGE) {
            return HttpResponse.erreur(400, "Une image ne se met pas en forme")
        }
        // Style de paragraphe du menu « Styles » (1.27, D-061) : chapeau ou bloc de code.
        if (corps.has("paragraphe")) return styleParagraphe(item, blocs, vise, corps)
        if (vise.type == BlockType.TABLE) return styleCellules(item, blocs, vise, corps)

        val effacer = corps.optBoolean("effacer", false)
        val cible = TextStyles.cible(
            longueur = vise.text.length,
            debut = corps.optInt("debut", 0),
            fin = corps.optInt("fin", 0),
            spans = vise.spans,
            effacer = effacer
        ) ?: return HttpResponse.json(JSONObject().put("ok", true).put("change", false).toString())

        val couleur = if (corps.has("couleur") && !corps.isNull("couleur")) {
            corps.optInt("couleur").coerceIn(0, Palette.accents.lastIndex)
        } else null
        val taille = if (corps.has("taille") && !corps.isNull("taille")) {
            corps.optInt("taille").coerceIn(-2, 3)
        } else null

        val attribut = Attribut.depuis(corps.optString("basculer").takeIf { it.isNotEmpty() })
        val portions = when {
            effacer -> TextStyles.clear(vise.spans, cible.first, cible.last)
            attribut != null -> TextStyles.basculer(vise.spans, cible.first, cible.last, attribut)
            else -> TextStyles.apply(
                vise.spans, cible.first, cible.last, couleur, taille,
                surligneur = surligneurDe(corps), retirerSurligneur = corps.optBoolean("retirerSurligneur", false),
                taillePt = taillePtDe(corps)
            )
        }

        poser(item.id, blocs.map { if (it.id == blocId) it.copy(spans = portions) else it })?.let { return it }
        return HttpResponse.json(JSONObject().put("ok", true).put("change", true).toString())
    }

    /**
     * Chapeau ou bloc de code sur les lignes visées (`debut`/`fin` dans le texte du bloc), avec les
     * règles du téléphone ([PageWord.basculerStyle]) : un second appui retire le style, un bloc de
     * code rejoint ceux qui le touchent. `paragraphe` vaut `chapeau`, `code`, ou `aucun` pour le
     * retirer (« Effacer les styles »). La page relit ensuite la note : rien n'est deviné en JS.
     */
    private fun styleParagraphe(item: Item, blocs: List<Block>, vise: Block, corps: JSONObject): HttpResponse {
        if (vise.type == BlockType.TABLE) return HttpResponse.erreur(400, "Un tableau ne prend pas de style de paragraphe")
        val valeur = corps.optString("paragraphe")
        val debut = corps.optInt("debut", 0).coerceIn(0, vise.text.length)
        val fin = corps.optInt("fin", debut).coerceIn(0, vise.text.length)
        val nouveaux = when (valeur) {
            Block.STYLE_CHAPEAU, Block.STYLE_CODE -> PageWord.basculerStyle(blocs, vise.id, debut, fin, valeur)
            "aucun" -> PageWord.definirStyle(blocs, vise.id, debut, fin, null)
            else -> return HttpResponse.erreur(400, "Style de paragraphe inconnu : « $valeur »")
        }
        val change = nouveaux != blocs
        if (change) poser(item.id, nouveaux)?.let { return it }
        return HttpResponse.json(JSONObject().put("ok", true).put("change", change).toString())
    }

    /**
     * Couleur ou taille pour des cellules de tableau : une portion de texte d'une cellule, ou
     * des cellules entières choisies à la souris.
     *
     * `cellules` est une liste de `{ ligne, colonne }`. Avec `entiere`, ou dès qu'il y a plusieurs
     * cellules, c'est tout leur texte qui est visé ; sinon, la sélection `debut`/`fin` dans la
     * cellule, avec les mêmes règles que pour un paragraphe (`TextStyles.cible`).
     */
    private fun styleCellules(item: Item, blocs: List<Block>, vise: Block, corps: JSONObject): HttpResponse {
        val table = vise.table ?: return HttpResponse.erreur(400, "Ce bloc n'est pas un tableau")
        val liste = corps.optJSONArray("cellules")
            ?: return HttpResponse.erreur(400, "Choisissez d'abord une ou plusieurs cellules")
        if (liste.length() == 0) return HttpResponse.erreur(400, "Choisissez d'abord une ou plusieurs cellules")
        if (liste.length() > CELLULES_STYLE_MAX) return HttpResponse.erreur(413, "Trop de cellules d'un coup")

        val effacer = corps.optBoolean("effacer", false)
        val entiere = corps.optBoolean("entiere", false) || liste.length() > 1
        val couleur = if (corps.has("couleur") && !corps.isNull("couleur")) {
            corps.optInt("couleur").coerceIn(0, Palette.accents.lastIndex)
        } else null
        val taille = if (corps.has("taille") && !corps.isNull("taille")) {
            corps.optInt("taille").coerceIn(-2, 3)
        } else null

        val attribut = Attribut.depuis(corps.optString("basculer").takeIf { it.isNotEmpty() })

        // Les portions visées, validées d'abord : une cellule hors du tableau refuse le tout.
        val visees = mutableListOf<Triple<Int, Int, IntRange>>()
        for (i in 0 until liste.length()) {
            val cellule = liste.optJSONObject(i) ?: return HttpResponse.erreur(400, "Cellule illisible")
            val ligne = cellule.optInt("ligne", -1)
            val colonne = cellule.optInt("colonne", -1)
            if (ligne !in 0 until table.rowCount || colonne !in 0 until table.colCount) {
                return HttpResponse.erreur(400, "Cellule hors du tableau")
            }
            val texte = table.rows[ligne].getOrElse(colonne) { "" }
            val portions = table.spansAt(ligne, colonne)
            val portee = if (entiere) {
                if (texte.isEmpty()) null else 0..texte.length
            } else {
                TextStyles.cible(texte.length, corps.optInt("debut", 0), corps.optInt("fin", 0), portions, effacer)
            } ?: continue
            visees += Triple(ligne, colonne, portee)
        }

        /*
         * Gras sur plusieurs cellules : UNE décision pour toutes. Si elles sont toutes déjà en
         * gras, on le retire ; sinon on le pose partout. Basculer cellule par cellule donnerait
         * un damier — celles qui étaient en gras perdraient leur gras, les autres le gagneraient.
         */
        val valeur = attribut != null && !visees.all { (l, c, p) ->
            TextStyles.entierementEn(table.spansAt(l, c), p.first, p.last, attribut)
        }

        var nouvelle = table
        var change = false
        visees.forEach { (ligne, colonne, portee) ->
            val portions = nouvelle.spansAt(ligne, colonne)
            val resultat = when {
                effacer -> TextStyles.clear(portions, portee.first, portee.last)
                attribut != null -> TextStyles.apply(portions, portee.first, portee.last, null, null, attribut = attribut, valeur = valeur)
                else -> TextStyles.apply(
                    portions, portee.first, portee.last, couleur, taille,
                    surligneur = surligneurDe(corps), retirerSurligneur = corps.optBoolean("retirerSurligneur", false),
                    taillePt = taillePtDe(corps)
                )
            }
            nouvelle = nouvelle.setCellSpans(ligne, colonne, resultat)
            change = true
        }
        if (change) {
            poser(item.id, blocs.map { if (it.id == vise.id) it.copy(table = nouvelle) else it })?.let { return it }
        }
        return HttpResponse.json(
            JSONObject()
                .put("ok", true)
                .put("change", change)
                .put("modifie", repo.find(item.id)?.updatedAt ?: 0L)
                .toString()
        )
    }

    /**
     * Fait pivoter une image d'un quart de tour. Le fichier est réécrit sur le téléphone ; la
     * page relit ensuite la note (le compteur de version de l'image change).
     */
    private fun pivoterImage(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")
        val vise = blocs.firstOrNull { it.id == corps.optString("bloc") }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        // `image` : une image de cellule de ce tableau (1.27, D-064) ; sinon l'image du bloc.
        val voulue = corps.optString("image").takeIf { it.isNotEmpty() }
        val reference = if (voulue != null) {
            vise.table?.trouverImage(voulue)?.second ?: return HttpResponse.erreur(404, "Image introuvable dans ce tableau")
        } else {
            vise.image ?: return HttpResponse.erreur(400, "Ce bloc n'est pas une image")
        }
        val quarts = if (corps.optInt("sens", 1) < 0) -1 else 1
        val tournee = ImageStore.pivoter(app, reference, quarts)
            ?: return HttpResponse.erreur(500, "Rotation impossible : image illisible")
        // Tourner une grande photo prend du temps : comme pour l'ajout, la note est relue, et seul
        // ce que la rotation change est reporté.
        fun reporter(image: ImageRef) =
            image.copy(width = tournee.width, height = tournee.height, version = tournee.version, mime = tournee.mime)
        return synchronized(verrouEcritures) {
            val frais = repo.find(item.id)?.let { access.blocksOf(it) }
                ?: return HttpResponse.erreur(423, "Note verrouillée ou supprimée")
            poser(item.id, frais.map {
                when {
                    it.id != vise.id -> it
                    voulue != null -> it.copy(table = it.table?.modifierImage(voulue, ::reporter))
                    else -> it.copy(image = it.image?.let(::reporter))
                }
            }) ?: HttpResponse.json(
                JSONObject().put("ok", true).put("modifie", repo.find(item.id)?.updatedAt ?: 0L).toString()
            )
        }
    }

    /** Surligneur demandé : une teinte de la palette, ou `null`. */
    private fun surligneurDe(corps: JSONObject): Int? =
        if (corps.has("surligneur") && !corps.isNull("surligneur")) {
            corps.optInt("surligneur").coerceIn(0, Palette.accents.lastIndex)
        } else null

    /** Taille en points demandée, bornée à la liste du ruban. */
    private fun taillePtDe(corps: JSONObject): Int? =
        if (corps.has("taillePt") && !corps.isNull("taillePt")) {
            corps.optInt("taillePt").coerceIn(0, 96)
        } else null

    /**
     * Colle un tableau copié ailleurs (Excel, page web) **en gardant sa forme** : chaque cellule
     * source dans sa propre cellule, à partir de la cellule visée, le tableau s'agrandissant
     * s'il le faut. La couleur du texte de chaque cellule source suit, ramenée à la teinte la
     * plus proche de la palette ; une cellule source sans couleur efface celle qui était là.
     *
     * `cellules` est une liste de lignes, chaque ligne une liste de `{ texte, couleur }`.
     *
     * Côté téléphone, et non dans la page : agrandir le tableau et poser les mises en forme
     * « ligne:colonne » est le travail du modèle, comme pour `/api/tableau`.
     */
    private fun coller(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")
        val vise = blocs.firstOrNull { it.id == corps.optString("bloc") }
            ?: return HttpResponse.erreur(404, "Bloc introuvable")
        val table = vise.table ?: return HttpResponse.erreur(400, "Ce bloc n'est pas un tableau")

        val depuisLigne = corps.optInt("ligne", -1)
        val depuisColonne = corps.optInt("colonne", -1)
        // La plus longue ligne, pas la première (`colCount`) : un tableau irrégulier (autre version,
        // fichier retouché) ne doit perdre aucune cellule au collage (D-043, comme le PC).
        val largeurTable = table.rows.maxOfOrNull { it.size } ?: 0
        if (depuisLigne !in 0 until table.rowCount || depuisColonne !in 0 until largeurTable) {
            return HttpResponse.erreur(400, "Cellule hors du tableau")
        }
        val grille = corps.optJSONArray("cellules") ?: return HttpResponse.erreur(400, "Rien à coller")
        if (grille.length() == 0) return HttpResponse.erreur(400, "Rien à coller")

        var largeurCollee = 0
        for (r in 0 until grille.length()) largeurCollee = maxOf(largeurCollee, grille.optJSONArray(r)?.length() ?: 0)
        if (depuisLigne + grille.length() > LIGNES_MAX) return HttpResponse.erreur(413, "Tableau trop haut (maximum $LIGNES_MAX lignes)")
        if (depuisColonne + largeurCollee > COLONNES_MAX) return HttpResponse.erreur(413, "Tableau trop large (maximum $COLONNES_MAX colonnes)")

        val colonnes = maxOf(largeurTable, depuisColonne + largeurCollee)
        val lignes = table.rows.map { ligne -> MutableList(colonnes) { c -> ligne.getOrElse(c) { "" } } }.toMutableList()
        while (lignes.size < depuisLigne + grille.length()) lignes += MutableList(colonnes) { "" }
        val portions = table.cellSpans.toMutableMap()

        var total = 0
        for (r in 0 until grille.length()) {
            val ligne = grille.optJSONArray(r) ?: continue
            for (c in 0 until ligne.length()) {
                val cellule = ligne.optJSONObject(c) ?: continue
                // Retours à la ligne gardés (une cellule Excel peut en contenir), autres
                // caractères de contrôle retirés.
                val texte = cellule.optString("texte").filter { it >= ' ' || it == '\n' || it == '\t' }
                if (texte.length > CELLULE_MAX) return HttpResponse.erreur(413, "Cellule trop longue")
                total += texte.length
                if (total > TOTAL_MAX) return HttpResponse.erreur(413, "Collage trop volumineux")

                val ligneCible = depuisLigne + r
                val colonneCible = depuisColonne + c
                lignes[ligneCible][colonneCible] = texte
                val cle = TableData.cellKey(ligneCible, colonneCible)
                val couleur = if (cellule.has("couleur") && !cellule.isNull("couleur")) {
                    cellule.optInt("couleur").coerceIn(0, Palette.accents.lastIndex)
                } else null
                if (couleur != null && texte.isNotEmpty()) {
                    portions[cle] = listOf(StyleSpan(0, texte.length, colorIndex = couleur))
                } else {
                    portions.remove(cle)
                }
            }
        }

        val nouvelle = table.copy(rows = lignes, cellSpans = portions)
        poser(item.id, blocs.map { if (it.id == vise.id) it.copy(table = nouvelle) else it })?.let { return it }
        return HttpResponse.json(
            JSONObject()
                .put("ok", true)
                .put("lignes", nouvelle.rowCount)
                .put("colonnes", nouvelle.colCount)
                .put("modifie", repo.find(item.id)?.updatedAt ?: 0L)
                .toString()
        )
    }

    // ---------------------------------------------------------------- écriture

    /**
     * Enveloppe commune à toute modification : méthode, réglage, et corps JSON.
     *
     * Le type `application/json` est exigé partout, pas seulement à l'appairage : c'est ce qui
     * empêche un formulaire hébergé sur un autre site de déclencher une écriture depuis le
     * navigateur de quelqu'un du réseau. Un formulaire HTML ne sait poser que trois types de
     * contenu, et `application/json` n'en fait pas partie.
     *
     * Une seule écriture à la fois : le serveur a huit fils, et chacune relit la note, la modifie
     * puis la réécrit. [longue] (images) prend elle-même le verrou, une fois l'image préparée.
     *
     * Et une réponse « ok » s'affiche « Enregistré » : elle ne part qu'une fois le fichier écrit.
     * Sinon (téléphone plein), 507 avec le corps habituel : la modification est dans la mémoire du
     * téléphone, et la date renvoyée évite à la page de se faire refuser son nouvel essai.
     *
     * [cumulable] : refaite, la demande ajouterait une seconde fois. Après un 507, la même demande
     * reçoit donc la première réponse, sans rien refaire.
     */
    private fun ecriture(
        requete: HttpRequest,
        longue: Boolean = false,
        cumulable: Boolean = false,
        action: (JSONObject) -> HttpResponse
    ): HttpResponse {
        if (requete.method != "POST") return HttpResponse.erreur(405, "Méthode refusée")
        if (requete.header("Content-Type")?.startsWith("application/json") != true) {
            return HttpResponse.erreur(415, "Type de contenu refusé")
        }
        if (!settings.webEdit.value) {
            return HttpResponse.erreur(403, "Modification désactivée dans les réglages du téléphone")
        }
        val corps = try {
            JSONObject(requete.bodyText)
        } catch (e: Exception) {
            return HttpResponse.erreur(400, "JSON illisible")
        }
        val demande = if (cumulable) empreinte(requete.path, corps) else null
        val faite = demande?.let(::dejaFaite)
        val reponse = faite ?: if (longue) action(corps) else synchronized(verrouEcritures) { action(corps) }
        if (reponse.status != 200) return reponse
        if (repo.ecrireMaintenant()) {
            demande?.let(nonEcrites::remove)
            return reponse
        }
        if (demande != null && faite == null) retenir(demande, corps, reponse)
        return HttpResponse.json(
            JSONObject(String(reponse.body, Charsets.UTF_8))
                .put("erreur", "Le téléphone n'a plus de place : la modification n'est pas enregistrée dans son fichier")
                .toString(),
            507
        )
    }

    private val verrouEcritures = Any()

    /** Demande faite en mémoire seulement : sa réponse, l'élément visé et sa date d'alors. */
    private class NonEcrite(val reponse: HttpResponse, val element: String, val modifie: Long?, val quand: Long)

    private val nonEcrites = java.util.Collections.synchronizedMap(
        object : LinkedHashMap<java.util.UUID, NonEcrite>() {
            override fun removeEldestEntry(ancienne: Map.Entry<java.util.UUID, NonEcrite>) = size > NON_ECRITES_MAX
        }
    )

    /** Ce que demande [corps], sans les identifiants de blocs, tirés à chaque essai. Rien n'en est lisible. */
    private fun empreinte(chemin: String, corps: JSONObject): java.util.UUID {
        val copie = JSONObject(corps.toString())
        val blocs = copie.optJSONArray("blocs")
        for (i in 0 until (blocs?.length() ?: 0)) blocs?.optJSONObject(i)?.remove("id")
        return java.util.UUID.nameUUIDFromBytes("$chemin $copie".toByteArray())
    }

    private fun retenir(demande: java.util.UUID, corps: JSONObject, reponse: HttpResponse) {
        val cree = JSONObject(String(reponse.body, Charsets.UTF_8)).optString("id")
        val element = cree.ifEmpty { corps.optString("id") }
        // Une création ne se confond plus avec la suivante dès qu'on a écrit dans la note créée.
        val modifie = if (cree.isEmpty()) null else repo.find(cree)?.updatedAt
        nonEcrites[demande] = NonEcrite(reponse, element, modifie, System.currentTimeMillis())
    }

    /** La réponse d'une même demande, faite il y a peu et toujours en place, ou `null`. */
    private fun dejaFaite(demande: java.util.UUID): HttpResponse? {
        val faite = nonEcrites[demande] ?: return null
        val element = repo.find(faite.element)
        val valable = element != null && !access.isLocked(element) &&
            (faite.modifie == null || faite.modifie == element.updatedAt) &&
            System.currentTimeMillis() - faite.quand in 0..NON_ECRITE_MS
        return if (valable) faite.reponse else null
    }

    /**
     * Écrit les blocs d'une note ; `null` si c'est fait, sinon le refus à renvoyer.
     *
     * Le coffre a pu se refermer depuis le contrôle, et sa clé avec lui : `stageBlocks` renonce
     * alors en silence, et « ok » ferait croire à la page qu'elle peut oublier la saisie.
     */
    private fun poser(noteId: String, blocs: List<Block>): HttpResponse? {
        val avant = repo.find(noteId)?.encrypted
        val aChiffrer = access.stageBlocks(noteId, blocs)
        access.flushPendingEncrypt()
        val apres = repo.find(noteId) ?: return HttpResponse.erreur(404, "Note introuvable")
        // Chiffrer deux fois le même texte ne donne jamais le même résultat : s'il n'a pas changé,
        // rien n'a été écrit.
        val ecrit = if (aChiffrer) apres.encrypted != avant else apres.lockOwnerId == null
        return if (ecrit) null else HttpResponse.erreur(423, "Note verrouillée")
    }

    /**
     * Dernière écriture de chaque page ouverte : note, date d'où elle partait, date obtenue, et
     * rang de cette écriture dans la page (−1 : page d'avant, qui ne l'envoie pas).
     *
     * Une réponse peut se perdre en route après l'écriture (Wi-Fi qui décroche) : la page repart
     * alors de l'ancienne date, et son propre texte passerait pour une modification du téléphone.
     */
    private data class EcritureDePage(val note: String, val base: Long, val modifie: Long, val revision: Long)

    private val ecrituresDesPages = object : LinkedHashMap<String, EcritureDePage>() {
        override fun removeEldestEntry(ancienne: Map.Entry<String, EcritureDePage>) = size > PAGES_MAX
    }

    private fun ecrireNote(requete: HttpRequest): HttpResponse = ecriture(requete) { corps ->
        val item = repo.find(corps.optString("id")) ?: return@ecriture HttpResponse.erreur(404, "Note introuvable")
        if (!item.isNote) return@ecriture HttpResponse.erreur(400, "Cet élément est un dossier")
        // Verrouillée : refus net. `stageBlocks` refuserait aussi, mais silencieusement — et un
        // enregistrement qui ne dit pas qu'il n'a rien enregistré est le pire des cas.
        if (access.isLocked(item)) return@ecriture HttpResponse.erreur(423, "Note verrouillée")

        // Concurrence entre les deux écrans : la page envoie la date de modification qu'elle
        // avait à l'ouverture. Si elle ne correspond plus, c'est que le téléphone a écrit entre
        // temps — et écraser silencieusement le travail de l'autre côté est exactement ce qu'un
        // pont ne doit jamais faire.
        // « Autre date », et non « plus récente » : la synchronisation peut poser une version plus
        // ancienne, choisie sur le PC.
        val base = corps.optLong("base", 0L)
        val page = corps.optString("page").take(64)
        val revision = corps.optLong("revision", -1L)
        val derniere = ecrituresDesPages[page]?.takeIf { it.note == item.id }
        val dejaRecue = derniere != null && derniere.base == base && derniere.modifie == item.updatedAt
        // Abandonnée par la page, puis arrivée après la suivante : elle remettrait l'ancien texte.
        val depassee = derniere != null && revision in 0 until derniere.revision
        if (depassee || (base > 0L && item.updatedAt != base && !dejaRecue)) {
            return@ecriture HttpResponse.erreur(
                409,
                "Cette note a été modifiée sur le téléphone : rechargez-la avant d'enregistrer"
            )
        }

        val recus = try {
            lireBlocs(corps.optJSONArray("blocs") ?: JSONArray())
        } catch (e: IllegalArgumentException) {
            return@ecriture HttpResponse.erreur(413, e.message.orEmpty())
        } catch (e: Exception) {
            return@ecriture HttpResponse.erreur(400, "Contenu illisible")
        }
        /*
         * Depuis la 1.15, la page tient elle-même ses portions à jour pendant la saisie (la vue
         * Word les écrit directement) et le dit par `portionsAJour`. Les recaler ici les
         * décalerait une seconde fois. Une page plus ancienne, encore en cache dans un
         * navigateur, ne l'envoie pas : le recalage d'autrefois s'applique alors.
         */
        val reportes = if (corps.optBoolean("portionsAJour", false)) recus else reporterMiseEnForme(item, recus)
        val actuels = access.blocksOf(item).orEmpty()
        val blocs = imagesDeCellulesConnues(reportes, actuels, retirees(item.id))
        suivreRetirees(item.id, actuels, blocs)

        // Le pont n'attend pas : contrairement à l'éditeur du téléphone, qui regroupe les
        // frappes, une requête d'enregistrement est déjà un geste délibéré.
        poser(item.id, blocs)?.let { return@ecriture it }

        val titre = corps.optString("titre").takeIf { corps.has("titre") }
        if (titre != null) repo.updateItem(item.id) { it.copy(title = nettoyerTitre(titre)) }

        val modifie = repo.find(item.id)?.updatedAt ?: 0L
        if (page.isNotEmpty()) ecrituresDesPages[page] = EcritureDePage(item.id, base, modifie, revision)
        HttpResponse.json(JSONObject().put("ok", true).put("modifie", modifie).toString())
    }

    private fun creer(corps: JSONObject): HttpResponse {
        val parentId = corps.optString("parent").takeIf { it.isNotBlank() }
        val parent = if (parentId != null) {
            repo.find(parentId) ?: return HttpResponse.erreur(404, "Dossier introuvable")
        } else null
        if (parent != null && !parent.isFolder) return HttpResponse.erreur(400, "La cible n'est pas un dossier")
        // Créer dans un dossier protégé exige sa clé : la note nouvelle doit naître chiffrée.
        if (parent != null && access.isLocked(parent)) {
            return HttpResponse.erreur(423, "Dossier verrouillé : ouvrez-le sur le téléphone")
        }

        val dossier = corps.optString("type") == "dossier"
        // Blocs initiaux (FR-087), lus avant toute écriture.
        val initiaux = if (corps.has("blocs") && !corps.isNull("blocs")) {
            if (dossier) return HttpResponse.erreur(400, "Un dossier n'a pas de blocs")
            try {
                lireBlocs(corps.optJSONArray("blocs") ?: return HttpResponse.erreur(400, "« blocs » doit être une liste"))
            } catch (e: IllegalArgumentException) {
                return HttpResponse.erreur(413, e.message.orEmpty())
            } catch (e: Exception) {
                return HttpResponse.erreur(400, "Contenu illisible")
            }
        } else emptyList()
        val owner = parent?.lockOwnerId
        // Dans un dossier protégé, le contenu naît chiffré : jamais un passage en clair sur le
        // disque, même bref. Sans clé (coffre refermé à l'instant), rien ne naît.
        val key = owner?.let {
            access.keyOf(it) ?: return HttpResponse.erreur(423, "Dossier verrouillé : ouvrez-le sur le téléphone")
        }
        // Copie d'une note (deux écrans l'ont modifiée) : elle garde ses images de cellule. Jamais
        // depuis un coffre vers l'extérieur.
        val source = corps.optString("copieDe").takeIf { it.isNotEmpty() }?.let(repo::find)
            ?.takeIf { it.lockOwnerId == null || it.lockOwnerId == owner }
        val maintenant = System.currentTimeMillis()
        val blocs = when {
            dossier -> emptyList()
            // Une note neuve n'a encore aucune image : une référence reçue ne désigne rien.
            initiaux.isNotEmpty() -> imagesDeCellulesConnues(
                initiaux,
                source?.let { access.blocksOf(it) }.orEmpty(),
                source?.let { retirees(it.id) }.orEmpty()
            )
            else -> listOf(Block(type = BlockType.TEXT, text = ""))
        }.let { repris ->
            if (source == null) repris
            else avecImagesCopiees(repris) ?: return HttpResponse.erreur(
                507, "Le téléphone n'a plus de place pour les images de cette note : elle n'est pas copiée"
            )
        }
        var item = Item(
            parentId = parentId,
            type = if (dossier) ItemType.FOLDER else ItemType.NOTE,
            title = nettoyerTitre(corps.optString("titre")),
            colorIndex = corps.optInt("couleur", 0).coerceIn(0, Palette.accents.lastIndex),
            createdAt = maintenant,
            updatedAt = maintenant,
            lockOwnerId = owner,
            blocks = blocs,
            imageIds = idsDesImages(blocs)
        )
        if (key != null && !dossier) {
            access.cache(item.id, item.blocks)
            item = item.copy(blocks = emptyList(), encrypted = access.encodeBlocks(key, item.blocks))
        }
        repo.upsert(item)
        return HttpResponse.json(JSONObject().put("id", item.id).toString())
    }

    /**
     * Les mêmes blocs, chaque image dans son propre fichier (`ImageStore.dupliquer`) : deux notes
     * sur un même fichier, et tourner la photo de l'une tournerait celle de l'autre. `null` si la
     * place manque ; une image qui n'a déjà plus de fichier lisible garde sa référence.
     */
    internal fun avecImagesCopiees(
        blocs: List<Block>,
        copier: (ImageRef) -> ImageRef? = { ImageStore.dupliquer(app, it) }
    ): List<Block>? {
        val copies = mutableListOf<String>()
        var place = true
        fun copie(image: ImageRef): ImageRef {
            val neuve = if (place) copier(image) else null
            if (neuve != null) copies += neuve.id
            else if (place && ImageStore.lire(app, image) != null) place = false
            return neuve ?: image
        }
        val neufs = blocs.map { bloc ->
            bloc.copy(
                image = bloc.image?.let(::copie),
                table = bloc.table?.let { t -> t.copy(cellImages = t.cellImages.mapValues { (_, images) -> images.map(::copie) }) }
            )
        }
        if (!place) ImageStore.effacer(app, copies)
        return if (place) neufs else null
    }

    /**
     * Retrouve l'élément visé par une requête d'écriture.
     *
     * Un élément verrouillé est refusé partout : non parce que le renommer divulguerait quoi que
     * ce soit, mais parce qu'un code à six chiffres deviné ne doit rien pouvoir faire du tout sur
     * un coffre fermé. La règle est plus simple à tenir — et à vérifier — qu'une liste
     * d'exceptions bénignes.
     */
    private fun cible(corps: JSONObject): Pair<Item?, HttpResponse?> {
        val item = repo.find(corps.optString("id"))
            ?: return null to HttpResponse.erreur(404, "Élément introuvable")
        if (access.isLocked(item)) {
            return null to HttpResponse.erreur(423, "Élément protégé et verrouillé")
        }
        return item to null
    }

    private fun renommer(corps: JSONObject): HttpResponse {
        val (item, refus) = cible(corps)
        if (item == null) return refus!!
        repo.updateItem(item.id) { it.copy(title = nettoyerTitre(corps.optString("titre"))) }
        return ok()
    }

    private fun couleur(corps: JSONObject): HttpResponse {
        val (item, refus) = cible(corps)
        if (item == null) return refus!!
        val index = corps.optInt("couleur", 0).coerceIn(0, Palette.accents.lastIndex)
        repo.updateItem(item.id) { it.copy(colorIndex = index) }
        return ok()
    }

    /**
     * Épingle : `valeur` (booléen, FR-087) fixe l'état — idempotent, rien n'est écrit s'il est
     * déjà celui-là ; sans `valeur`, bascule comme avant. La réponse dit l'état final.
     */
    private fun epingler(corps: JSONObject): HttpResponse {
        val (item, refus) = cible(corps)
        if (item == null) return refus!!
        val valeur = if (corps.has("valeur") && !corps.isNull("valeur")) {
            corps.opt("valeur") as? Boolean
                ?: return HttpResponse.erreur(400, "« valeur » doit être un booléen")
        } else null
        val voulu = valeur ?: !item.pinned
        if (voulu != item.pinned) repo.updateItem(item.id) { it.copy(pinned = voulu) }
        return HttpResponse.json(JSONObject().put("ok", true).put("epingle", voulu).toString())
    }

    /**
     * Ajoute des blocs au début ou à la fin d'une note (FR-087), sans que le client renvoie
     * toute la note — donc sans le 409 d'un `POST /api/note` dont la `base` aurait vieilli.
     * Un identifiant de bloc déjà présent dans la note est remplacé par un neuf.
     */
    private fun ajouter(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (!item.isNote) return HttpResponse.erreur(400, "Cet élément est un dossier")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val position = corps.optString("position", "fin")
        if (position != "fin" && position != "debut") {
            return HttpResponse.erreur(400, "« position » vaut « fin » ou « debut »")
        }
        val recus = try {
            lireBlocs(corps.optJSONArray("blocs") ?: JSONArray())
        } catch (e: IllegalArgumentException) {
            return HttpResponse.erreur(413, e.message.orEmpty())
        } catch (e: Exception) {
            return HttpResponse.erreur(400, "Contenu illisible")
        }
        if (recus.isEmpty()) return HttpResponse.erreur(400, "Aucun bloc à ajouter")
        val actuels = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")
        val pris = actuels.map { it.id }.toMutableSet()
        val neufs = recus.map { bloc ->
            (if (bloc.id in pris) bloc.copy(id = java.util.UUID.randomUUID().toString()) else bloc)
                .also { pris += it.id }
        }
        val tous = imagesDeCellulesConnues(if (position == "debut") neufs + actuels else actuels + neufs, actuels)
        try {
            verifierBlocs(tous)
        } catch (e: IllegalArgumentException) {
            return HttpResponse.erreur(413, e.message.orEmpty())
        }
        poser(item.id, tous)?.let { return it }
        return HttpResponse.json(
            JSONObject()
                .put("ok", true)
                .put("ajoutes", neufs.size)
                .put("modifie", repo.find(item.id)?.updatedAt ?: 0L)
                .toString()
        )
    }

    /**
     * Remplace un texte dans les paragraphes et listes d'une note (FR-087), sans tenir compte
     * des majuscules, comme la recherche de la vue Word : même calcul (`PageWord.remplacerTout`),
     * mises en forme recalées (`TextStyles.remap`). `tout` (vrai par défaut) : toutes les
     * occurrences, sinon la première. Rien n'est écrit si le contenu ne change pas.
     */
    private fun remplacer(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Note introuvable")
        if (!item.isNote) return HttpResponse.erreur(400, "Cet élément est un dossier")
        if (access.isLocked(item)) return HttpResponse.erreur(423, "Note verrouillée")
        val chercher = corps.optString("chercher")
        if (chercher.isEmpty()) return HttpResponse.erreur(400, "« chercher » est vide")
        if (!corps.has("remplacer") || corps.isNull("remplacer")) {
            return HttpResponse.erreur(400, "« remplacer » manque")
        }
        val par = corps.optString("remplacer")
        if (chercher.length > TEXTE_MAX || par.length > TEXTE_MAX) {
            return HttpResponse.erreur(413, "Texte trop long (maximum $TEXTE_MAX caractères)")
        }
        val tout = corps.optBoolean("tout", true)
        val blocs = access.blocksOf(item) ?: return HttpResponse.erreur(423, "Note verrouillée")
        val (nouveaux, nombre) = if (tout) PageWord.remplacerTout(blocs, chercher, par)
        else remplacerPremier(blocs, chercher, par)
        if (nombre > 0 && nouveaux != blocs) {
            try {
                verifierBlocs(nouveaux)
            } catch (e: IllegalArgumentException) {
                return HttpResponse.erreur(413, e.message.orEmpty())
            }
            poser(item.id, nouveaux)?.let { return it }
        }
        return HttpResponse.json(
            JSONObject()
                .put("ok", true)
                .put("remplacements", nombre)
                .put("modifie", repo.find(item.id)?.updatedAt ?: 0L)
                .toString()
        )
    }

    /** La première occurrence seulement, avec les règles de `PageWord.remplacerTout`. */
    private fun remplacerPremier(blocs: List<Block>, cherche: String, par: String): Pair<List<Block>, Int> {
        var fait = false
        val nouveaux = blocs.map { bloc ->
            if (fait || bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) return@map bloc
            val i = bloc.text.indexOf(cherche, ignoreCase = true)
            if (i < 0) return@map bloc
            fait = true
            val texte = bloc.text.substring(0, i) + par + bloc.text.substring(i + cherche.length)
            bloc.copy(text = texte, spans = TextStyles.remap(bloc.spans, bloc.text, texte))
        }
        return nouveaux to if (fait) 1 else 0
    }

    /**
     * Déplacement.
     *
     * Volontairement limité aux éléments **non protégés**, de et vers des dossiers non protégés :
     * un déplacement qui change de coffre exige de re-chiffrer tout le sous-arbre avec l'autre
     * clé (`NotesViewModel.moveItem`). Refaire ce parcours ici, en double, serait la meilleure
     * façon de le faire diverger de celui du téléphone — et une divergence, sur du chiffrement,
     * s'appelle une note illisible.
     */
    private fun deplacer(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Élément introuvable")
        val cibleId = corps.optString("parent").takeIf { it.isNotBlank() }
        val cible = if (cibleId != null) {
            repo.find(cibleId) ?: return HttpResponse.erreur(404, "Dossier introuvable")
        } else null
        if (cible != null && !cible.isFolder) return HttpResponse.erreur(400, "La cible n'est pas un dossier")
        if (cibleId == item.id) return HttpResponse.erreur(400, "Un dossier ne peut pas se contenir lui-même")
        if (item.isFolder && cibleId != null && repo.descendants(item.id).any { it.id == cibleId }) {
            return HttpResponse.erreur(400, "Un dossier ne peut pas entrer dans l'un des siens")
        }
        if (item.isProtected || cible?.isProtected == true) {
            return HttpResponse.erreur(
                403,
                "Un élément protégé se déplace depuis le téléphone : la clé doit changer"
            )
        }
        repo.updateItem(item.id) { it.copy(parentId = cibleId) }
        return ok()
    }

    private fun supprimer(corps: JSONObject): HttpResponse {
        val item = repo.find(corps.optString("id")) ?: return HttpResponse.erreur(404, "Élément introuvable")
        // Supprimer un coffre verrouillé depuis le PC détruirait un contenu que le pont n'a
        // même pas le droit de lire.
        if (access.isLocked(item)) {
            return HttpResponse.erreur(423, "Élément protégé et verrouillé")
        }
        val descendants = repo.descendants(item.id)
        // ⚠️ Et le même raisonnement un cran plus loin : un dossier **en clair** peut abriter un
        // coffre fermé. Le supprimer emporterait ce coffre avec lui — une destruction définitive
        // décidée depuis le PC, sur un contenu que le pont ne peut pas lire.
        if (descendants.any { access.isLocked(it) }) {
            return HttpResponse.erreur(
                423,
                "Ce dossier contient un élément protégé et verrouillé : supprimez-le depuis le téléphone"
            )
        }
        val partis = listOf(item.id) + descendants.map { it.id }
        access.forget(partis)
        repo.delete(item.id, Suppressions.ORIGINE_PONT)
        return ok()
    }

    private fun ok(): HttpResponse = HttpResponse.json(JSONObject().put("ok", true).toString())

    /**
     * Fait suivre la mise en forme quand le texte a changé.
     *
     * La page web ne sait pas modifier les couleurs ni les tailles — elle renvoie telles quelles
     * les portions mises en forme qu'elle a reçues. Or leurs bornes sont des positions dans le
     * texte : ajouter un mot en début de ligne les décalerait toutes, et la couleur se
     * retrouverait sur les mauvais caractères.
     *
     * `TextStyles.remap` est exactement ce que l'éditeur du téléphone applique à chaque frappe.
     * L'employer ici plutôt que de réinventer un calcul garantit qu'un même texte modifié des
     * deux côtés donne le même résultat — et qu'une note mise en couleur sur le téléphone
     * survit à une correction faite depuis le PC.
     */
    private fun reporterMiseEnForme(item: Item, recus: List<Block>): List<Block> {
        val avant = access.blocksOf(item)?.associateBy { it.id } ?: return recus
        return recus.map { bloc ->
            val ancien = avant[bloc.id] ?: return@map bloc
            val texte = if (ancien.text == bloc.text) bloc
            else bloc.copy(spans = TextStyles.remap(bloc.spans, ancien.text, bloc.text))
            // Même raisonnement pour les cellules de tableau, qui portent leurs propres portions.
            val tableAvant = ancien.table
            val tableApres = texte.table
            if (tableAvant == null || tableApres == null) return@map texte
            // Type explicite : réaffecter une variable annule l'inférence de non-nullité que le
            // compilateur venait de faire sur `tableApres`.
            var table: TableData = tableApres
            tableApres.rows.forEachIndexed { ligne, cellules ->
                cellules.forEachIndexed { colonne, valeur ->
                    val precedent = tableAvant.rows.getOrNull(ligne)?.getOrNull(colonne) ?: return@forEachIndexed
                    if (precedent == valeur) return@forEachIndexed
                    val portions = tableApres.spansAt(ligne, colonne)
                    if (portions.isEmpty()) return@forEachIndexed
                    table = table.setCellSpans(ligne, colonne, TextStyles.remap(portions, precedent, valeur))
                }
            }
            texte.copy(table = table)
        }
    }

    // ---------------------------------------------------------------- validation

    /**
     * Images de cellules reçues du réseau (1.27, D-064) : seules restent celles que la note porte
     * déjà ([actuels]) — une image naît par `POST /api/image`, qui pose son fichier. Pour
     * chacune, la référence du téléphone est reprise (clé, dimensions, version) ; seule la
     * largeur du navigateur vient de la page, bornée. Une référence inconnue, ou bricolée (la clé
     * d'une image d'une autre note), est retirée : elle ne pourrait que désigner un fichier qui
     * n'est pas le sien.
     */
    private fun imagesDeCellulesConnues(
        recus: List<Block>,
        actuels: List<Block>,
        /** Images que la page a retirées de cette note ([retireesParLaPage]), si leur fichier est là. */
        retirees: Map<String, ImageRef> = emptyMap()
    ): List<Block> {
        if (recus.none { it.table?.cellImages?.isNotEmpty() == true }) return recus
        val connues = retirees.filterKeys { ImageStore.existe(app, it) } +
            actuels.flatMap { it.images }.associateBy { it.id }
        return recus.map { bloc ->
            val table = bloc.table ?: return@map bloc
            if (table.cellImages.isEmpty()) return@map bloc
            val gardees = table.cellImages.mapValues { (_, images) ->
                images.mapNotNull { recue ->
                    connues[recue.id]?.copy(
                        largeurPc = recue.largeurPc.let { if (it > 0) it.coerceIn(LARGEUR_PC_MIN, ImageRef.LARGEUR_PC_MAX) else 0 }
                    )
                }.distinctBy { it.id }.take(IMAGES_PAR_CELLULE_MAX)
            }.filterValues { it.isNotEmpty() }
            bloc.copy(table = table.copy(cellImages = gardees))
        }
    }

    /**
     * Relit les blocs envoyés par le navigateur.
     *
     * Le format est celui du modèle (`Block` est sérialisable), ce qui fait que les mises en
     * forme et les tableaux traversent l'aller-retour sans perte. En contrepartie, ce qui arrive
     * ici vient du réseau : les bornes ci-dessous existent pour qu'une requête bricolée ne
     * puisse pas faire enfler le fichier de notes jusqu'à remplir le téléphone.
     */
    private fun lireBlocs(tableau: JSONArray): List<Block> {
        require(tableau.length() <= BLOCS_MAX) { "Trop de blocs (maximum $BLOCS_MAX)" }
        val blocs = json.decodeFromString(blockListSerializer, tableau.toString())
        verifierBlocs(blocs)
        return blocs
    }

    /** Les bornes d'une note entière ; `IllegalArgumentException` (message pour le client) sinon. */
    private fun verifierBlocs(blocs: List<Block>) {
        require(blocs.size <= BLOCS_MAX) { "Trop de blocs (maximum $BLOCS_MAX)" }
        var total = 0
        blocs.forEach { bloc ->
            total += bloc.text.length
            require(bloc.text.length <= TEXTE_MAX) { "Bloc trop long (maximum $TEXTE_MAX caractères)" }
            bloc.table?.let { table ->
                require(table.rowCount <= LIGNES_MAX) { "Tableau trop haut (maximum $LIGNES_MAX lignes)" }
                require(table.colCount <= COLONNES_MAX) { "Tableau trop large (maximum $COLONNES_MAX colonnes)" }
                table.rows.forEach { ligne ->
                    ligne.forEach { cellule ->
                        total += cellule.length
                        require(cellule.length <= CELLULE_MAX) { "Cellule trop longue" }
                    }
                }
                require(table.cellImages.size <= CELLULES_STYLE_MAX) { "Trop de cellules avec des images" }
                require(table.cellImages.values.all { it.size <= IMAGES_PAR_CELLULE_MAX }) { "Trop d'images dans une cellule" }
            }
        }
        require(blocs.sumOf { it.images.size } <= BLOCS_MAX) { "Trop d'images (maximum $BLOCS_MAX)" }
        require(total <= TOTAL_MAX) { "Note trop volumineuse (maximum $TOTAL_MAX caractères)" }
    }

    /**
     * Un titre vient du réseau et finit dans une notification, un nom de fichier d'export et un
     * en-tête HTTP. Les caractères de contrôle en sont retirés ici, une fois pour toutes.
     */
    private fun nettoyerTitre(brut: String): String =
        brut.filter { it >= ' ' || it == '\t' }.trim().debut(TITRE_MAX)

    /** Bornes de ce qui vient du réseau ; reprises par [SyncApi]. */
    internal companion object {
        /** Version de l'API d'automatisation, rendue par `/api/etat` (voir [etat]). */
        const val VERSION_API = 1
        const val BLOCS_MAX = 2_000
        const val TEXTE_MAX = 200_000
        const val LIGNES_MAX = 5_000
        const val COLONNES_MAX = 100
        const val CELLULE_MAX = 10_000
        const val TOTAL_MAX = 2_000_000
        const val CELLULES_STYLE_MAX = 20_000
        /** Images d'une même cellule (1.27, D-064). */
        const val IMAGES_PAR_CELLULE_MAX = 50
        /** Images de cellule retirées par la page dont on garde la référence, par note. */
        const val RETIREES_MAX = 200
        /** Pages dont on garde la dernière écriture. */
        const val PAGES_MAX = 32
        /** Demandes faites en mémoire seulement qu'on sait reconnaître, et pendant combien de temps. */
        const val NON_ECRITES_MAX = 20
        const val NON_ECRITE_MS = 10 * 60_000L
        /** Largeur d'image la plus petite qu'accepte le navigateur, en pixels CSS. */
        const val LARGEUR_PC_MIN = 48

        /** `/api/rechercher` (FR-087) : résultats par défaut et au plus, longueur de l'extrait. */
        const val LIMITE_PAR_DEFAUT = 20
        const val LIMITE_MAX = 100
        const val EXTRAIT_MAX = 160
        const val RECHERCHE_MAX = 1_000
        private val MARQUES = Regex("\\p{Mn}+")
    }
}
