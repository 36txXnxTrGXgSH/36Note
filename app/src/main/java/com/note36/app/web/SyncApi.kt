package com.note36.app.web

import android.content.Context
import com.note36.app.BuildConfig
import com.note36.app.Note36App
import com.note36.app.data.Coffres
import com.note36.app.data.Crypto
import com.note36.app.data.Empreinte
import com.note36.app.data.ImageStore
import com.note36.app.data.idsDesImages
import com.note36.app.data.Item
import com.note36.app.data.NoteAccess
import com.note36.app.data.NotesRepository
import com.note36.app.data.TITRE_MAX
import com.note36.app.data.TableData
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray

/**
 * Adresses `/api/sync/…` : la synchronisation avec 36Note pour Windows (fiche FR-081 du dépôt
 * Windows ; décisions D-004 à D-006).
 *
 * ## Ce qui diffère du reste du pont
 * Le reste du pont montre des notes **à lire** : contenu déchiffré si la note est ouverte, rien
 * sinon. Ici, le PC échange les éléments **tels qu'ils sont stockés** dans `36note.json` : une
 * note protégée part et revient sous sa forme chiffrée (`encrypted`), que ce code ne déchiffre
 * jamais et ne sait pas déchiffrer sans la clé. Les décisions se prennent par empreinte de
 * contenu ([Empreinte], D-005), jamais par date.
 *
 * ## Qui peut appeler
 * [WebRouter] ne laisse arriver ici que les connexions venues du téléphone lui-même (le câble USB
 * avec `adb forward`), sauf si le réglage « Autoriser la synchronisation par le Wi-Fi ou le
 * Bluetooth » est activé (D-004), et toujours avec le jeton d'appairage. L'écriture
 * (`/api/sync/appliquer`) exige en plus le réglage « modification depuis le PC », comme le
 * reste du pont, et le type `application/json`.
 *
 * ## Les adresses
 * - `GET /api/sync/etat` : manifeste — identifiant, empreinte et date de chaque élément, avis de
 *   suppression ; aucun titre, aucun contenu.
 * - `POST /api/sync/lire {ids}` : les éléments demandés, tels que stockés.
 * - `GET /api/sync/image?id=` : le fichier `.img` tel quel (texte base64 chiffré).
 * - `POST /api/sync/appliquer {ecrire, supprimer, images}` : écritures et suppressions
 *   conditionnées par l'empreinte que le PC a vue, en **une** mutation du dépôt.
 */
class SyncApi(context: Context) {

    private val contexte = context.applicationContext
    private val app = contexte as Note36App
    private val repo: NotesRepository = app.repository
    private val access: NoteAccess = app.access
    private val settings = app.settings
    private val json = repo.json

    fun traiter(requete: HttpRequest): HttpResponse = when (requete.path) {
        "/api/sync/etat" -> if (requete.method == "GET") etat() else refusMethode()
        "/api/sync/lire" -> corpsJson(requete) { lire(it) }
        "/api/sync/image" -> if (requete.method == "GET") image(requete) else refusMethode()
        "/api/sync/appliquer" -> {
            if (!settings.webEdit.value) {
                HttpResponse.erreur(403, "Modification désactivée dans les réglages du téléphone")
            } else {
                corpsJson(requete) { appliquer(it) }
            }
        }
        else -> HttpResponse.erreur(404, "Point d'entrée inconnu")
    }

    // ---------------------------------------------------------------- lecture

    private fun etat(): HttpResponse {
        // Un chiffrement en attente (frappe récente dans une note protégée) est écrit d'abord :
        // sinon l'empreinte annoncée serait celle d'un état que le PC ne recevrait jamais.
        access.flushPendingEncrypt()
        // Le PC retient cet état comme un accord. S'il n'est que dans la mémoire du téléphone, un
        // arrêt le ferait revenir en arrière, et le PC y verrait une modification à recopier.
        if (!repo.ecrireMaintenant()) return telephonePlein()
        nettoyerImages()
        val items = repo.items.value
        val empreintes = items.associate { it.id to Empreinte.de(it) }
        val presentes = ImageStore.presentes(contexte)
        val absentes = items.flatMap { imagesDe(it) }.filterTo(LinkedHashSet()) { it !in presentes }
        val corps = buildJsonObject {
            put("api", VERSION_API)
            put("appareil", settings.identifiantAppareil())
            put("version", BuildConfig.VERSION_NAME)
            // D-032 : le PC vérifie qu'il a reçu la liste entière avant de rien supprimer.
            put("nombre", empreintes.size)
            put("empreinteListe", Empreinte.deListe(empreintes))
            putJsonArray("elements") {
                items.forEach { item ->
                    addJsonObject {
                        put("id", item.id)
                        put("empreinte", empreintes.getValue(item.id))
                        put("modifie", item.updatedAt)
                    }
                }
            }
            // Une note pareille des deux côtés peut avoir perdu une photo ici : le PC la renvoie.
            putJsonArray("imagesAbsentes") { absentes.forEach { add(JsonPrimitive(it)) } }
            putJsonArray("suppressions") {
                repo.suppressions.tous().forEach { avis ->
                    addJsonObject {
                        put("id", avis.id)
                        put("supprimeLe", avis.supprimeLe)
                        put("origine", avis.origine)
                    }
                }
            }
        }
        return HttpResponse.json(corps.toString())
    }

    private fun lire(corps: JsonObject): HttpResponse {
        val ids = identifiants(corps["ids"]) ?: return HttpResponse.erreur(400, "Liste d'identifiants invalide")
        access.flushPendingEncrypt()
        val parId = repo.items.value.associateBy { it.id }
        val reponse = buildJsonObject {
            putJsonArray("elements") {
                ids.forEach { id -> parId[id]?.let { add(json.encodeToJsonElement(Item.serializer(), it)) } }
            }
            putJsonArray("absents") { ids.filter { it !in parId }.forEach { add(JsonPrimitive(it)) } }
        }
        return HttpResponse.json(reponse.toString())
    }

    private fun image(requete: HttpRequest): HttpResponse {
        val id = requete.query["id"]?.takeIf { ID.matches(it) }
            ?: return HttpResponse.erreur(400, "Identifiant d'image invalide")
        val contenu = ImageStore.lireChiffre(contexte, id) ?: return HttpResponse.erreur(404, "Image absente")
        return HttpResponse.text(contenu)
    }

    // ---------------------------------------------------------------- écriture

    private class Ecriture(val item: Item, val attendue: String?, val ancienne: Item?)

    private class Resultat(val id: String, val statut: Int, val erreur: String? = null)

    private fun appliquer(corps: JsonObject): HttpResponse {
        val ecritures = (corps["ecrire"] ?: JsonArray(emptyList())) as? JsonArray
            ?: return HttpResponse.erreur(400, "« ecrire » doit être une liste")
        val suppressions = (corps["supprimer"] ?: JsonArray(emptyList())) as? JsonArray
            ?: return HttpResponse.erreur(400, "« supprimer » doit être une liste")
        val images = (corps["images"] ?: JsonObject(emptyMap())) as? JsonObject
            ?: return HttpResponse.erreur(400, "« images » doit être un objet")
        if (ecritures.size > LISTE_MAX || suppressions.size > LISTE_MAX || images.size > LISTE_MAX) {
            return HttpResponse.erreur(400, "Plus de $LISTE_MAX entrées dans une liste")
        }

        // Lecture et validation de chaque entrée, hors verrou : rien n'est encore touché.
        val resultats = linkedMapOf<String, Resultat>()
        val demandes = mutableListOf<Pair<Item, String?>>()
        val ordreEcrits = mutableListOf<String>()
        for (entree in ecritures) {
            val objet = entree as? JsonObject ?: return HttpResponse.erreur(400, "Écriture illisible")
            val item = try {
                json.decodeFromJsonElement(Item.serializer(), objet["item"] ?: JsonNull)
            } catch (e: Exception) {
                val id = ((objet["item"] as? JsonObject)?.get("id") as? JsonPrimitive)?.content
                if (id == null || !ID.matches(id)) return HttpResponse.erreur(400, "Élément illisible")
                if (id in ordreEcrits) return HttpResponse.erreur(400, "Élément $id présent deux fois")
                ordreEcrits += id
                resultats[id] = Resultat(id, 400, "Élément illisible")
                continue
            }
            val attendue = empreinte(objet["empreinteAttendue"])
                ?: return HttpResponse.erreur(400, "Empreinte attendue invalide pour ${item.id.take(64)}")
            if (!ID.matches(item.id)) return HttpResponse.erreur(400, "Identifiant invalide")
            if (item.id in ordreEcrits) return HttpResponse.erreur(400, "Élément ${item.id} présent deux fois")
            ordreEcrits += item.id
            // Née hors bornes sur ce téléphone (très long tableau importé, titre collé d'avant la 1.28),
            // une note y est déjà : la refuser au retour bloquerait tous ses changements, sans fin.
            val defaut = defaut(item) ?: horsBornes(item).let { exces ->
                if (exces.isEmpty()) null
                else (exces - repo.find(item.id)?.let(::horsBornes).orEmpty()).firstOrNull()
            }
            if (defaut != null) {
                resultats[item.id] = Resultat(item.id, 400, defaut)
            } else {
                demandes += item to attendue.valeur
            }
        }
        val retraits = mutableListOf<Pair<String, String>>()
        for (entree in suppressions) {
            val objet = entree as? JsonObject ?: return HttpResponse.erreur(400, "Suppression illisible")
            val id = (objet["id"] as? JsonPrimitive)?.takeIf { it.isString }?.content
            if (id == null || !ID.matches(id)) return HttpResponse.erreur(400, "Identifiant invalide")
            val attendue = empreinte(objet["empreinteAttendue"])?.valeur
                ?: return HttpResponse.erreur(400, "Empreinte attendue obligatoire pour supprimer $id")
            if (id in ordreEcrits || retraits.any { it.first == id }) {
                return HttpResponse.erreur(400, "Élément $id à la fois écrit et supprimé, ou présent deux fois")
            }
            retraits += id to attendue
        }
        val imagesRecues = mutableMapOf<String, String>()
        for ((id, valeur) in images) {
            val contenu = (valeur as? JsonPrimitive)?.takeIf { it.isString }?.content
            if (!ID.matches(id) || contenu == null) return HttpResponse.erreur(400, "Image invalide")
            imagesRecues[id] = contenu
        }

        // Reçue de nouveau, une image n'est plus à effacer.
        aNettoyer.removeAll(imagesRecues.keys)
        // Images nouvelles posées AVANT la mutation (FR-112, comme le PC en FR-107) : une image
        // qui ne s'écrit pas fait refuser les éléments qui la citent.
        val nouvelles = poserNouvelles(imagesRecues, demandes, resultats)
        val posees = nouvelles.filterValues { it.statut == 200 }.keys

        // Le chiffrement en attente est écrit avant de comparer les empreintes.
        access.flushPendingEncrypt()

        var acceptees = emptyList<Ecriture>()
        var avant = emptyMap<String, Item>()
        var chiffres = emptySet<String>()
        val supprimes = try {
            repo.appliquerSynchro { base ->
                avant = base.associateBy { it.id }
                val calcul = calculer(base, demandes, retraits, resultats)
                acceptees = calcul.ecrites
                chiffres = calcul.chiffres
                calcul.base to calcul.supprimes
            }
        } catch (t: Throwable) {
            // Mutation en échec : aucune image nouvelle ne reste sans sa note.
            effacerSansElement(posees)
            throw t
        }

        // Caches et clés : ce qui a été remplacé ou supprimé ne doit plus être servi de mémoire.
        access.forgetContent(acceptees.map { it.item.id } + chiffres)
        acceptees.filter { it.ancienne?.lock != null && !Coffres.memeCle(it.ancienne.lock, it.item.lock) }
            .forEach { access.forget(listOf(it.item.id)) }
        access.forget(supprimes)

        // Une image peut accompagner un élément accepté ou déjà à jour (envoi repris après coup).
        val ecritsOk = demandes.map { it.first }.filter { resultats[it.id]?.statut == 200 }
        // Images nouvelles dont l'élément a été refusé : retirées, ni image sans note.
        val citeesOk = ecritsOk.flatMap { imagesDe(it) }.toSet()
        effacerSansElement(posees - citeesOk)
        // Remplacements : après la mutation, avec la clé lue dans le bloc de l'élément écrit.
        val autres = poserImages(imagesRecues.filterKeys { it !in nouvelles }, ecritsOk).associateBy { it.id }
        val reponseImages = imagesRecues.keys.map { id ->
            val nouvelle = nouvelles[id]
            when {
                nouvelle == null -> autres.getValue(id)
                nouvelle.statut == 200 && id !in citeesOk -> Resultat(id, 409, "Image citée par aucun élément écrit")
                else -> nouvelle
            }
        }
        // Même raison que pour l'état : l'accord ne part qu'une fois le fichier écrit. En cas de
        // refus, l'ancien fichier cite encore les anciennes images : elles restent.
        aNettoyer += (supprimes.mapNotNull { avant[it] } + acceptees.mapNotNull { it.ancienne }).flatMap { imagesDe(it) }
        if (!repo.ecrireMaintenant()) return telephonePlein()
        nettoyerImages()

        val apres = repo.items.value.associateBy { it.id }
        val reponse = buildJsonObject {
            putJsonArray("ecrits") {
                ordreEcrits.forEach { id -> add(resultat(resultats.getValue(id), apres[id])) }
            }
            putJsonArray("supprimes") {
                retraits.forEach { (id, _) -> add(resultat(resultats.getValue(id), apres[id])) }
            }
            putJsonArray("images") { reponseImages.forEach { add(resultat(it, null)) } }
        }
        return HttpResponse.json(reponse.toString())
    }

    /** 507 : le PC n'enregistre aucun accord et recommencera ; le dépôt réessaie de son côté. */
    private fun telephonePlein() = HttpResponse.erreur(
        507,
        "Le téléphone n'a pas pu enregistrer ses notes : libérez de la place s'il est plein, puis synchronisez à nouveau"
    )

    private data class Calcul(
        val base: List<Item>,
        val ecrites: List<Ecriture>,
        val supprimes: Set<String>,
        /** Éléments chiffrés au passage parce qu'ils entraient en clair dans un coffre ouvert. */
        val chiffres: Set<String>,
    )

    /**
     * Sous le verrou d'écriture du dépôt : compare les empreintes à l'état réel, puis retire ce
     * qui rendrait l'arborescence incohérente (dossier supprimé qui garderait un enfant, élément
     * écrit dont le parent manque, cycle) ou une note illisible (chiffrée avec le nouveau mot de
     * passe d'un dossier refusé), jusqu'à stabilité ; enfin applique la règle des coffres
     * ([Coffres.verifier], D-028), qui chiffre ce qui entre en clair dans un coffre ouvert ou
     * refuse toute l'opération.
     */
    private fun calculer(
        base: List<Item>,
        demandes: List<Pair<Item, String?>>,
        retraits: List<Pair<String, String>>,
        resultats: MutableMap<String, Resultat>,
    ): Calcul {
        val actuels = base.associateBy { it.id }
        val ecrites = mutableMapOf<String, Ecriture>()
        for ((item, attendue) in demandes) {
            val actuel = actuels[item.id]
            val empreinteActuelle = actuel?.let { Empreinte.de(it) }
            when {
                // Déjà dans cet état (synchro rejouée) : rien à faire, et ce n'est pas un conflit.
                empreinteActuelle != null && empreinteActuelle == Empreinte.de(item) ->
                    resultats[item.id] = Resultat(item.id, 200)
                attendue == null && actuel != null ->
                    resultats[item.id] = Resultat(item.id, 409, "Élément déjà présent sur le téléphone")
                attendue != null && empreinteActuelle != attendue ->
                    resultats[item.id] = Resultat(
                        item.id, 409,
                        if (actuel == null) "Élément absent du téléphone" else "Élément modifié sur le téléphone"
                    )
                else -> {
                    ecrites[item.id] = Ecriture(item, attendue, actuel)
                    resultats[item.id] = Resultat(item.id, 200)
                }
            }
        }
        val retires = mutableSetOf<String>()
        for ((id, attendue) in retraits) {
            val actuel = actuels[id]
            when {
                actuel == null -> resultats[id] = Resultat(id, 200)
                Empreinte.de(actuel) != attendue ->
                    resultats[id] = Resultat(id, 409, "Élément modifié sur le téléphone")
                else -> {
                    retires += id
                    resultats[id] = Resultat(id, 200)
                }
            }
        }

        // Dossiers refusés dont le mot de passe changeait : ils gardent ici le leur.
        val verrousRefuses = demandes.map { it.first }
            .filter { it.lock != null && it.id !in ecrites && !Coffres.memeCle(it.lock, actuels[it.id]?.lock) }
            .mapTo(mutableSetOf()) { it.id }

        while (true) {
            val final = etatFinal(base, ecrites, retires)
            val parId = final.associateBy { it.id }
            var change = false
            // Un dossier supprimé ne doit garder aucun enfant : le PC doit les nommer tous.
            for (id in retires.toList()) {
                if (final.any { it.parentId == id }) {
                    retires -= id
                    resultats[id] = Resultat(id, 409, "Le dossier contient des éléments non supprimés")
                    change = true
                }
            }
            for (ecriture in ecrites.values.toList()) {
                val id = ecriture.item.id
                val parent = ecriture.item.parentId
                val refus = when {
                    parent != null && parent !in parId -> "Dossier parent absent"
                    parent != null && !parId.getValue(parent).isFolder -> "Le parent n'est pas un dossier"
                    cycle(id, parId) -> "Arborescence circulaire"
                    // Chiffrée avec le mot de passe refusé, elle serait illisible ici.
                    ecriture.item.encrypted != null && ecriture.item.lockOwnerId in verrousRefuses ->
                        "Son dossier protégé a changé sur le téléphone"
                    else -> null
                }
                if (refus != null) {
                    ecrites -= id
                    val verrou = ecriture.item.lock
                    if (verrou != null && !Coffres.memeCle(verrou, ecriture.ancienne?.lock)) verrousRefuses += id
                    resultats[id] = Resultat(id, 409, refus)
                    change = true
                }
            }
            if (!change) break
        }

        // Arborescence saine : reste la cohérence des coffres (D-028), sur ce même état final.
        // Un écart que le chiffrement ne répare pas refuse toute l'opération : rien n'est écrit.
        val final = etatFinal(base, ecrites, retires)
        return when (
            val verdict = Coffres.verifier(final, ecrites.keys, actuels, retires, access::keyOf, access::encodeBlocks)
        ) {
            is Coffres.Conforme -> {
                // La forme réellement stockée (chiffrée au passage) est celle qui sert ensuite.
                val stockes = verdict.elements.associateBy { it.id }
                val retenues = ecrites.values.map { e ->
                    if (e.item.id in verdict.chiffres) Ecriture(stockes.getValue(e.item.id), e.attendue, e.ancienne) else e
                }
                Calcul(verdict.elements, retenues, retires, verdict.chiffres)
            }
            is Coffres.Refus -> {
                val raison = "Opération refusée : ${verdict.raison} (${verdict.elements.take(5).joinToString()})"
                (ecrites.keys + retires).forEach { resultats[it] = Resultat(it, 409, raison) }
                Calcul(base, emptyList(), emptySet(), emptySet())
            }
        }
    }

    private fun etatFinal(base: List<Item>, ecrites: Map<String, Ecriture>, retires: Set<String>): List<Item> {
        val presents = base.map { it.id }.toSet()
        return base.filter { it.id !in retires }.map { ecrites[it.id]?.item ?: it } +
            ecrites.values.filter { it.item.id !in presents }.map { it.item }
    }

    private fun cycle(id: String, parId: Map<String, Item>): Boolean {
        val vus = mutableSetOf(id)
        var courant = parId[id]?.parentId
        while (courant != null) {
            if (!vus.add(courant)) return true
            courant = parId[courant]?.parentId
        }
        return false
    }

    /**
     * Images reçues déjà présentes sur le téléphone (les nouvelles sont posées avant la mutation,
     * [poserNouvelles]) : acceptées seulement si un élément écrit (ou déjà à jour) dans cette même
     * requête les cite, donc **après** la mutation admise. Posées si absentes ; remplacées
     * seulement si leur **contenu déchiffré** diffère (rotation faite sur le PC), avec la clé lue
     * dans le bloc de l'élément — note protégée : coffre ouvert ; clé inconnue (coffre fermé) :
     * si l'empreinte du chiffré change (FR-107 du dépôt Windows). Une image reçue illisible avec
     * la clé du bloc ne remplace jamais une image locale lisible (409), et si la locale est
     * illisible elle aussi, la locale est gardée (D-037 du dépôt Windows).
     */
    private fun poserImages(recues: Map<String, String>, ecrits: List<Item>): List<Resultat> {
        val citees = ecrits.flatMap { imagesDe(it) }.toSet()
        val cles = ecrits.flatMap { access.blocksOf(it) ?: emptyList() }
            .flatMap { it.images }
            .associate { it.id to it.key }
        return recues.map { (id, contenu) ->
            when {
                id !in citees -> Resultat(id, 409, "Image citée par aucun élément écrit")
                !chiffreValide(contenu) -> Resultat(id, 400, "Contenu d'image invalide")
                else -> {
                    val actuel = ImageStore.lireChiffre(contexte, id)
                    when (if (actuel == null) Decision.POSER else decider(actuel, contenu, cles[id])) {
                        Decision.GARDER -> Resultat(id, 200)
                        Decision.ILLISIBLE -> Resultat(id, 409, "Image illisible avec la clé de son élément")
                        Decision.POSER ->
                            if (ImageStore.reposerChiffre(contexte, id, contenu)) Resultat(id, 200)
                            else Resultat(id, 500, "Écriture de l'image impossible")
                        Decision.REMPLACER ->
                            if (ImageStore.remplacerChiffre(contexte, id, contenu)) Resultat(id, 200)
                            else Resultat(id, 500, "Écriture de l'image impossible")
                    }
                }
            }
        }
    }

    /**
     * Images **nouvelles** (aucun fichier sur le téléphone) citées par un élément à écrire :
     * posées avant la mutation, par écriture atomique. Si l'une ne s'écrit pas, les éléments qui
     * la citent sont retirés de [demandes] et refusés (500) : ni note sans image, ni image sans
     * note ; la synchronisation suivante les renverra ensemble. Rend identifiant → résultat.
     */
    private fun poserNouvelles(
        recues: Map<String, String>,
        demandes: MutableList<Pair<Item, String?>>,
        resultats: MutableMap<String, Resultat>,
    ): Map<String, Resultat> {
        val citees = demandes.flatMap { imagesDe(it.first) }.toSet()
        val traitees = linkedMapOf<String, Resultat>()
        for ((id, contenu) in recues) {
            if (id !in citees || !chiffreValide(contenu) || ImageStore.existe(contexte, id)) continue
            traitees[id] = if (ImageStore.remplacerChiffre(contexte, id, contenu)) Resultat(id, 200)
            else Resultat(id, 500, "Écriture de l'image impossible")
        }
        val echecs = traitees.filterValues { it.statut != 200 }.keys
        if (echecs.isNotEmpty()) {
            demandes.removeAll { (item, _) ->
                val refuse = imagesDe(item).any { it in echecs }
                if (refuse) {
                    resultats[item.id] = Resultat(item.id, 500, "Écriture d'une de ses images impossible : réessayez")
                }
                refuse
            }
        }
        return traitees
    }

    /** Efface celles de [ids] qu'aucun élément du dépôt ne cite. */
    private fun effacerSansElement(ids: Set<String>) {
        if (ids.isEmpty()) return
        val citees = repo.items.value.flatMap { imagesDe(it) }.toSet()
        val orphelines = ids - citees
        if (orphelines.isNotEmpty()) ImageStore.effacer(contexte, orphelines)
    }

    private enum class Decision { GARDER, POSER, REMPLACER, ILLISIBLE }

    /** Image déjà présente : faut-il la remplacer par [recu] ? */
    private fun decider(actuel: String, recu: String, cle: String?): Decision {
        if (actuel == recu) return Decision.GARDER
        if (cle == null) return Decision.REMPLACER // empreintes du chiffré différentes
        val secrete = runCatching { Crypto.keyFromBytes(Crypto.unb64(cle)) }.getOrNull() ?: return Decision.REMPLACER
        val ancien = runCatching { Crypto.decrypt(secrete, actuel) }.getOrNull()
        val nouveau = runCatching { Crypto.decrypt(secrete, recu) }.getOrNull()
        return when {
            // Les deux illisibles avec la clé du bloc : la locale reste (comme le PC, D-037 du
            // dépôt Windows) ; rien ne prouve que la reçue vaille mieux.
            nouveau == null -> if (ancien == null) Decision.GARDER else Decision.ILLISIBLE
            ancien == null -> Decision.REMPLACER
            ancien.contentEquals(nouveau) -> Decision.GARDER
            else -> Decision.REMPLACER
        }
    }

    /** Efface, une fois le fichier des notes écrit, les images de [aNettoyer] que plus rien ne cite. */
    private fun nettoyerImages() {
        val candidates = aNettoyer.toSet()
        effacerSansElement(candidates)
        aNettoyer.removeAll(candidates)
    }

    /** Images d'un élément : `imageIds` (lisible même chiffré) et les blocs en clair. */
    private fun imagesDe(item: Item): List<String> =
        item.imageIds + idsDesImages(item.blocks)

    private fun chiffreValide(contenu: String): Boolean = try {
        contenu.length <= IMAGE_MAX && Crypto.unb64(contenu).size >= CHIFFRE_MIN
    } catch (e: Exception) {
        false
    }

    /** Ce qui interdit d'écrire cet élément, ou `null`. */
    private fun defaut(item: Item): String? {
        val ids = listOfNotNull(item.parentId, item.lockOwnerId) + item.imageIds +
            item.blocks.map { it.id } + idsDesImages(item.blocks)
        return when {
            ids.any { !ID.matches(it) } -> "Identifiant invalide"
            item.parentId == item.id -> "Élément parent de lui-même"
            // Un élément protégé voyage chiffré (D-004) : du texte en clair dans une note protégée
            // contournerait le coffre.
            item.lockOwnerId != null && item.blocks.isNotEmpty() -> "Élément protégé envoyé en clair"
            item.lock != null && item.lockOwnerId != item.id -> "Verrou incohérent"
            else -> null
        }
    }

    /** Tout ce qu'une note a de trop grand pour le pont ; vide si elle tient dans ses bornes. */
    private fun horsBornes(item: Item): Set<String> = buildSet {
        val blocs = item.blocks
        if (item.title.length > TITRE_MAX || item.title.any { it < ' ' && it != '\t' }) add("Titre invalide")
        if (blocs.size > WebApi.BLOCS_MAX) add("Trop de blocs")
        if (blocs.any { it.text.length > WebApi.TEXTE_MAX }) add("Bloc trop long")
        if (blocs.sumOf { it.text.length } > WebApi.TOTAL_MAX) add("Note trop longue")
        if (blocs.any { it.table?.let(::tableauTropGrand) == true }) add("Tableau trop grand")
        if (maxOf(idsDesImages(blocs).size, item.imageIds.size) > WebApi.BLOCS_MAX) add("Trop d'images")
        if ((item.encrypted?.length ?: 0) > WebApi.TOTAL_MAX * 4) add("Contenu chiffré trop long")
    }

    private fun tableauTropGrand(table: TableData): Boolean =
        table.rows.size > WebApi.LIGNES_MAX ||
            table.rows.any { it.size > WebApi.COLONNES_MAX || it.any { c -> c.length > WebApi.CELLULE_MAX } } ||
            table.cellSpans.size > WebApi.CELLULES_STYLE_MAX ||
            table.cellImages.size > WebApi.CELLULES_STYLE_MAX

    // ---------------------------------------------------------------- outils

    private class Attendue(val valeur: String?)

    /** Empreinte attendue : `null` (absente ou `null`) ou 64 caractères hexadécimaux minuscules. */
    private fun empreinte(element: JsonElement?): Attendue? = when {
        element == null || element is JsonNull -> Attendue(null)
        element is JsonPrimitive && element.isString && EMPREINTE.matches(element.content) -> Attendue(element.content)
        else -> null
    }

    private fun identifiants(element: JsonElement?): List<String>? {
        val liste = element as? JsonArray ?: return null
        if (liste.size > LISTE_MAX) return null
        return liste.map { valeur ->
            (valeur as? JsonPrimitive)?.takeIf { it.isString && ID.matches(it.content) }?.content ?: return null
        }.distinct()
    }

    private fun resultat(r: Resultat, actuel: Item?): JsonObject = buildJsonObject {
        put("id", r.id)
        put("statut", r.statut)
        if (actuel != null) put("empreinte", Empreinte.de(actuel))
        r.erreur?.let { put("erreur", it) }
    }

    private fun corpsJson(requete: HttpRequest, action: (JsonObject) -> HttpResponse): HttpResponse {
        if (requete.method != "POST") return refusMethode()
        if (requete.header("Content-Type")?.startsWith("application/json") != true) {
            return HttpResponse.erreur(415, "Type de contenu refusé")
        }
        val corps = try {
            json.parseToJsonElement(requete.bodyText) as? JsonObject
        } catch (e: Exception) {
            null
        } ?: return HttpResponse.erreur(400, "JSON illisible")
        return action(corps)
    }

    private fun refusMethode() = HttpResponse.erreur(405, "Méthode refusée")

    internal companion object {
        /** Version du protocole de synchronisation annoncée par `/api/sync/etat`. */
        const val VERSION_API = 1

        /** Éléments au plus par liste d'une requête (lecture, écriture, suppression, images). */
        const val LISTE_MAX = 500

        /** Texte base64 d'une image chiffrée : 16 Mio d'octets, en base64, plus l'IV. */
        const val IMAGE_MAX = 24 * 1024 * 1024

        /** Plus petite charge chiffrée possible : IV de 12 octets et étiquette de 16 octets. */
        const val CHIFFRE_MIN = 28

        /** Identifiants admis : ceux d'Android (UUID) et de Windows, rien qui sorte d'un dossier. */
        val ID = Regex("^[A-Za-z0-9-]{1,64}$")

        val EMPREINTE = Regex("^[0-9a-f]{64}$")

        /**
         * Images retirées d'un élément, à effacer une fois le fichier des notes écrit. Il a pu être
         * refusé (téléphone plein) : la requête suivante, même refaite, ne les nomme plus.
         */
        private val aNettoyer: MutableSet<String> = java.util.concurrent.ConcurrentHashMap.newKeySet()
    }
}
