package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.Empreinte
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.Suppressions
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.int
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.DataOutputStream
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.URL

/**
 * Adresses `/api/sync/…` du pont (fiche FR-081 du dépôt Windows), interrogées comme
 * [PontWebTest] par de vraies requêtes HTTP sur `127.0.0.1` — c'est-à-dire comme le câble USB
 * avec `adb forward`. Les refus « venus du réseau » sont vérifiés en appelant le routeur avec une
 * adresse distante posée à la main. Toutes les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class SyncPontTest {

    private lateinit var app: Note36App
    private lateinit var appairage: Pairing
    private lateinit var routeur: WebRouter
    private var serveur: HttpServer? = null
    private var port = 0
    private var jeton: String = ""
    private val lecteur = Json { ignoreUnknownKeys = true }

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
        port = ServerSocket(0).use { it.localPort }
        appairage = Pairing()
        routeur = WebRouter(app, appairage)
        serveur = HttpServer(port) { routeur.traiter(it) }.also { it.start() }
        jeton = appairage.appairer(appairage.code, "PC test").orEmpty()
        assertTrue(jeton.isNotEmpty())
    }

    @After
    fun tearDown() {
        serveur?.stop()
        serveur = null
    }

    // ------------------------------------------------------------ qui peut appeler

    private fun depuis(adresse: String, avecJeton: Boolean = true): Int {
        val entetes = buildMap {
            put("host", "192.168.1.5:$port")
            if (avecJeton) put("x-36-jeton", jeton)
        }
        val requete = HttpRequest("GET", "/api/sync/etat", emptyMap(), entetes, ByteArray(0), InetAddress.getByName(adresse))
        return routeur.traiter(requete).status
    }

    @Test
    fun `hors du cable USB, la synchronisation est refusee par defaut`() {
        assertFalse(app.settings.syncReseau.value)
        assertEquals(403, depuis("192.168.1.20"))
        // Même sans jeton : le refus passe avant, rien n'est appris de l'appairage.
        assertEquals(403, depuis("192.168.1.20", avecJeton = false))
        assertEquals(200, depuis("127.0.0.1"))
        // Le reste du pont, lui, reste ouvert au réseau.
        val arbre = HttpRequest("GET", "/api/arbre", emptyMap(), mapOf("host" to "192.168.1.5", "x-36-jeton" to jeton),
            ByteArray(0), InetAddress.getByName("192.168.1.20"))
        assertEquals(200, routeur.traiter(arbre).status)
    }

    @Test
    fun `le reglage ouvre la synchronisation au reseau, jeton toujours exige`() {
        app.settings.setSyncReseau(true)
        assertEquals(200, depuis("192.168.1.20"))
        assertEquals(401, depuis("192.168.1.20", avecJeton = false))
    }

    @Test
    fun `sans jeton, rien ne sort`() {
        creerNote("Courses", "lait")
        val (statut, corps) = get("/api/sync/etat", avecJeton = false)
        assertEquals(401, statut)
        assertFalse(corps.contains("empreinte"))
        assertEquals(401, post("/api/sync/lire", """{"ids":[]}""", avecJeton = false).first)
    }

    @Test
    fun `les ecritures exigent du JSON et le reglage de modification`() {
        assertEquals(415, post("/api/sync/appliquer", "{}", type = "text/plain").first)
        assertEquals(405, get("/api/sync/appliquer").first)
        app.settings.setWebEdit(false)
        assertEquals(403, post("/api/sync/appliquer", "{}").first)
    }

    // ------------------------------------------------------------ lecture

    @Test
    fun `l'etat donne identifiants, empreintes et avis, sans titre ni contenu`() {
        val note = creerNote("Titre confidentiel", "texte confidentiel")
        val partie = creerNote("Partie", "")
        app.repository.delete(partie.id)
        val (statut, corps) = get("/api/sync/etat")
        assertEquals(200, statut)
        assertFalse(corps.contains("confidentiel"))
        val etat = lecteur.parseToJsonElement(corps).jsonObject
        assertEquals(1, etat.getValue("api").jsonPrimitive.int)
        assertEquals(app.settings.identifiantAppareil(), etat.getValue("appareil").jsonPrimitive.content)
        val element = etat.getValue("elements").jsonArray.map { it.jsonObject }
            .single { it.getValue("id").jsonPrimitive.content == note.id }
        assertEquals(setOf("id", "empreinte", "modifie"), element.keys)
        assertEquals(Empreinte.de(app.repository.find(note.id)!!), element.getValue("empreinte").jsonPrimitive.content)
        // D-032 : nombre et empreinte de la liste entière.
        val elements = etat.getValue("elements").jsonArray.map { it.jsonObject }
        assertEquals(elements.size, etat.getValue("nombre").jsonPrimitive.int)
        val liste = elements.associate { it.getValue("id").jsonPrimitive.content to it.getValue("empreinte").jsonPrimitive.content }
        assertEquals(Empreinte.deListe(liste), etat.getValue("empreinteListe").jsonPrimitive.content)
        val avis = etat.getValue("suppressions").jsonArray.map { it.jsonObject }
            .single { it.getValue("id").jsonPrimitive.content == partie.id }
        assertEquals(Suppressions.ORIGINE_TELEPHONE, avis.getValue("origine").jsonPrimitive.content)
    }

    @Test
    fun `lire rend les elements tels que stockes, une note protegee toujours chiffree`() {
        val (cle, coffre, secrete) = coffre("contenu secret")
        // Même coffre ouvert sur le téléphone : la synchronisation ne déchiffre jamais.
        app.access.open(coffre.id, cle)
        val ordinaire = creerNote("Ordinaire", "bonjour")
        val (statut, corps) = post(
            "/api/sync/lire", """{"ids":["${secrete.id}","${ordinaire.id}","absente-1"]}"""
        )
        assertEquals(200, statut)
        assertFalse("Aucun texte déchiffré ne doit partir", corps.contains("contenu secret"))
        val reponse = lecteur.parseToJsonElement(corps).jsonObject
        val elements = reponse.getValue("elements").jsonArray.map {
            app.repository.json.decodeFromJsonElement(Item.serializer(), it)
        }
        assertEquals(app.repository.find(secrete.id), elements.first { it.id == secrete.id })
        assertNotNull(elements.first { it.id == secrete.id }.encrypted)
        assertTrue(elements.first { it.id == secrete.id }.blocks.isEmpty())
        assertEquals("bonjour", elements.first { it.id == ordinaire.id }.blocks.single().text)
        assertEquals("absente-1", reponse.getValue("absents").jsonArray.single().jsonPrimitive.content)
        assertEquals(400, post("/api/sync/lire", """{"ids":["../36note"]}""").first)
    }

    @Test
    fun `l'image est servie telle quelle, et un identifiant douteux est refuse`() {
        ImageStore.fichier(app, "img-1").also { it.parentFile?.mkdirs() }.writeText("CHIFFRE-TEL-QUEL")
        assertEquals(200 to "CHIFFRE-TEL-QUEL", get("/api/sync/image?id=img-1"))
        assertEquals(404, get("/api/sync/image?id=img-2").first)
        assertEquals(400, get("/api/sync/image?id=..%2F36note").first)
    }

    @Test
    fun `l'etat annonce les images citees dont le fichier manque`() {
        val la = com.note36.app.data.ImageRef(id = "photo-la", key = Crypto.b64(ByteArray(32)))
        ImageStore.fichier(app, la.id).writeText("chiffré")
        val note = creerNote("Album", "")
        app.repository.updateItem(note.id) {
            it.copy(blocks = listOf(Block(id = "i", type = BlockType.IMAGE, image = la)), imageIds = listOf(la.id, "photo-perdue"))
        }
        val absentes = lecteur.parseToJsonElement(get("/api/sync/etat").second).jsonObject
            .getValue("imagesAbsentes").jsonArray.map { it.jsonPrimitive.content }
        assertEquals(listOf("photo-perdue"), absentes)
        // Le PC renvoie la note telle quelle avec sa photo : elle est posée.
        val actuelle = app.repository.find(note.id)!!
        val contenu = Crypto.b64(ByteArray(64))
        val reponse = appliquer(ecrire(actuelle, Empreinte.de(actuelle), mapOf("photo-perdue" to contenu)))
        assertEquals(200, statutDe(reponse, "images", "photo-perdue"))
        assertEquals(contenu, ImageStore.lireChiffre(app, "photo-perdue"))
        assertTrue(get("/api/sync/etat").second.contains("\"imagesAbsentes\":[]"))
    }

    // ------------------------------------------------------------ écriture

    /** Titre collé avant la 1.28, très long tableau importé : le PC doit pouvoir changer la note quand même. */
    @Test
    fun `une note nee trop grande ici se modifie depuis le PC, une nouvelle est refusee`() {
        val table = com.note36.app.data.TableData(rows = listOf(List(WebApi.COLONNES_MAX + 1) { "x" }))
        for (grande in listOf(
            Item(id = "titre", title = "t".repeat(300)),
            Item(id = "lignes", title = "un\ndeux"),
            Item(id = "blocs", blocks = List(WebApi.BLOCS_MAX + 1) { Block(id = "b$it") }),
            Item(id = "tableau", blocks = listOf(Block(id = "t", type = BlockType.TABLE, table = table))),
        )) {
            assertEquals(grande.id, 400, statutDe(appliquer(ecrire(grande, null)), "ecrits", grande.id))
            app.repository.upsert(grande)
            val epinglee = grande.copy(pinned = true, updatedAt = grande.updatedAt + 1)
            assertEquals(grande.id, 200, statutDe(appliquer(ecrire(epinglee, Empreinte.de(grande))), "ecrits", grande.id))
            assertTrue(app.repository.find(grande.id)!!.pinned)
        }
        // Deux bornes dépassées à la fois : corriger l'une ne bute pas sur l'autre.
        val double = Item(id = "double", title = "t".repeat(300), blocks = List(WebApi.BLOCS_MAX + 1) { Block(id = "b$it") })
        app.repository.upsert(double)
        val raccourcie = double.copy(title = "court")
        assertEquals(200, statutDe(appliquer(ecrire(raccourcie, Empreinte.de(double))), "ecrits", "double"))
        assertEquals("court", app.repository.find("double")!!.title)
        // La borne corrigée vaut de nouveau.
        assertEquals(400, statutDe(appliquer(ecrire(double, Empreinte.de(raccourcie))), "ecrits", "double"))
        // Mais elle ne dépasse pas une autre borne au passage, et reste soumise à ses règles.
        val titre = app.repository.find("titre")!!
        val pire = titre.copy(title = "court", blocks = List(WebApi.BLOCS_MAX + 1) { Block(id = "b$it") })
        assertEquals(400, statutDe(appliquer(ecrire(pire, Empreinte.de(titre))), "ecrits", "titre"))
        assertEquals(400, statutDe(appliquer(ecrire(titre.copy(parentId = "../x"), Empreinte.de(titre))), "ecrits", "titre"))
    }

    @Test
    fun `creer puis modifier par empreinte, 409 si le telephone a change`() {
        val nouvelle = Item(id = "venue-du-pc", title = "Du PC", updatedAt = 1_000,
            blocks = listOf(Block(id = "b1", text = "premier jet")))
        val creation = appliquer(ecrire(nouvelle, null))
        assertEquals(200, statutDe(creation, "ecrits", nouvelle.id))
        assertEquals("premier jet", app.repository.find(nouvelle.id)!!.blocks.single().text)
        // Rejouée : déjà dans cet état, pas un conflit.
        assertEquals(200, statutDe(appliquer(ecrire(nouvelle, null)), "ecrits", nouvelle.id))

        val vue = Empreinte.de(nouvelle)
        // Le téléphone modifie la note : l'empreinte vue par le PC ne correspond plus.
        app.repository.updateItem(nouvelle.id) { it.copy(title = "Retouchée au téléphone") }
        val modifiee = nouvelle.copy(blocks = listOf(Block(id = "b1", text = "second jet")))
        val conflit = appliquer(ecrire(modifiee, vue))
        assertEquals(409, statutDe(conflit, "ecrits", nouvelle.id))
        assertEquals("Retouchée au téléphone", app.repository.find(nouvelle.id)!!.title)
        // Une création sur un identifiant déjà présent est aussi un conflit.
        assertEquals(409, statutDe(appliquer(ecrire(modifiee, null)), "ecrits", nouvelle.id))

        val actuelle = Empreinte.de(app.repository.find(nouvelle.id)!!)
        assertEquals(200, statutDe(appliquer(ecrire(modifiee, actuelle)), "ecrits", nouvelle.id))
        assertEquals("second jet", app.repository.find(nouvelle.id)!!.blocks.single().text)
    }

    @Test
    fun `supprimer par empreinte, avis d'origine synchro`() {
        val note = creerNote("À supprimer", "x")
        val faux = appliquer(supprimer(note.id, "0".repeat(64)))
        assertEquals(409, statutDe(faux, "supprimes", note.id))
        assertNotNull(app.repository.find(note.id))

        val bon = appliquer(supprimer(note.id, Empreinte.de(app.repository.find(note.id)!!)))
        assertEquals(200, statutDe(bon, "supprimes", note.id))
        assertNull(app.repository.find(note.id))
        assertEquals(Suppressions.ORIGINE_SYNCHRO, app.repository.suppressions.avisDe(note.id)?.origine)
        // Déjà absent : rien à faire, pas un conflit.
        assertEquals(200, statutDe(appliquer(supprimer(note.id, "0".repeat(64))), "supprimes", note.id))
    }

    @Test
    fun `un dossier ne part pas sans tout son contenu, un element ne s'ecrit pas sans son parent`() {
        val dossier = creerDossier("Classeur")
        val enfant = creerNote("Feuille", "y", parent = dossier.id)
        val seul = appliquer(supprimer(dossier.id, Empreinte.de(app.repository.find(dossier.id)!!)))
        assertEquals(409, statutDe(seul, "supprimes", dossier.id))
        assertNotNull(app.repository.find(dossier.id))

        val tout = appliquer(
            """{"supprimer":[${supprimerEntree(dossier.id)},${supprimerEntree(enfant.id)}]}"""
        )
        assertEquals(200, statutDe(tout, "supprimes", dossier.id))
        assertEquals(200, statutDe(tout, "supprimes", enfant.id))
        assertNull(app.repository.find(enfant.id))

        val orpheline = Item(id = "orpheline", parentId = "dossier-inconnu", title = "Perdue")
        assertEquals(409, statutDe(appliquer(ecrire(orpheline, null)), "ecrits", orpheline.id))
        assertNull(app.repository.find(orpheline.id))
    }

    @Test
    fun `un element protege envoye en clair est refuse`() {
        val enClair = Item(id = "fuite", title = "Coffre", lockOwnerId = "coffre-pc",
            blocks = listOf(Block(id = "b1", text = "secret en clair")))
        val reponse = appliquer(ecrire(enClair, null))
        assertEquals(400, statutDe(reponse, "ecrits", enClair.id))
        assertNull(app.repository.find(enClair.id))
    }

    // ------------------------------------------------------------ cohérence des coffres

    /** Revue de FR-081, bloquant 1 : une note en clair ne peut pas naître dans un coffre fermé. */
    @Test
    fun `une note en clair posee dans un coffre ferme est refusee`() {
        val (_, coffre, _) = coffre("secret")
        val intruse = Item(id = "intruse", parentId = coffre.id, title = "Dans le coffre",
            blocks = listOf(Block(id = "b1", text = "en clair")))
        assertEquals(409, statutDe(appliquer(ecrire(intruse, null)), "ecrits", intruse.id))
        assertNull(app.repository.find(intruse.id))
        // Un sous-dossier en clair non plus.
        val sousDossier = Item(id = "sous-dossier", parentId = coffre.id, type = ItemType.FOLDER, title = "Sous")
        assertEquals(409, statutDe(appliquer(ecrire(sousDossier, null)), "ecrits", sousDossier.id))
    }

    /** D-028 : un écart de coffre refuse toute l'opération, y compris l'écriture sans rapport. */
    @Test
    fun `un coffre ferme refuse toute la requete, rien n est ecrit`() {
        val (_, coffre, _) = coffre("secret")
        val voisine = Item(id = "voisine", title = "Sans rapport", blocks = listOf(Block(id = "b1", text = "libre")))
        val intruse = Item(id = "intruse", parentId = coffre.id, title = "Dans le coffre",
            blocks = listOf(Block(id = "b1", text = "en clair")))
        val reponse = appliquer(deuxEcritures(voisine, null, intruse, null))
        assertEquals(409, statutDe(reponse, "ecrits", voisine.id))
        assertEquals(409, statutDe(reponse, "ecrits", intruse.id))
        assertNull(app.repository.find(voisine.id))
        assertNull(app.repository.find(intruse.id))
    }

    /** D-028 : coffre ouvert sur le téléphone, la note en clair venue du PC y est chiffrée. */
    @Test
    fun `une note en clair posee dans un coffre ouvert y est chiffree`() {
        val (cle, coffre, _) = coffre("secret")
        app.access.open(coffre.id, cle)
        val arrivee = Item(id = "arrivee", parentId = coffre.id, title = "Arrivée",
            blocks = listOf(Block(id = "b1", text = "écrite sur le PC")))
        val reponse = appliquer(ecrire(arrivee, null))
        assertEquals(200, statutDe(reponse, "ecrits", arrivee.id))
        val stockee = app.repository.find(arrivee.id)!!
        assertEquals(coffre.id, stockee.lockOwnerId)
        assertTrue(stockee.blocks.isEmpty())
        assertNotNull(stockee.encrypted)
        assertEquals("écrite sur le PC", app.access.blocksOf(stockee)!!.single().text)
        // L'empreinte renvoyée est celle de la forme réellement stockée, chiffrée.
        val renvoyee = reponse.getValue("ecrits").jsonArray.map { it.jsonObject }
            .first { it.getValue("id").jsonPrimitive.content == arrivee.id }
        assertEquals(Empreinte.de(stockee), renvoyee["empreinte"]?.jsonPrimitive?.content)
    }

    /** Revue de FR-081, bloquant 2 : retirer ou changer le verrou laisserait les notes indéchiffrables. */
    @Test
    fun `retirer ou changer le verrou d un coffre dont les notes le designent est refuse`() {
        val (_, coffre, secrete) = coffre("secret")
        val sansVerrou = coffre.copy(lock = null, lockOwnerId = null)
        assertEquals(409, statutDe(appliquer(ecrire(sansVerrou, Empreinte.de(coffre))), "ecrits", coffre.id))
        assertEquals(coffre.lock, app.repository.find(coffre.id)!!.lock)

        val autreVerrou = coffre.copy(lock = Crypto.createLock("autre-mot-de-passe").first)
        assertEquals(409, statutDe(appliquer(ecrire(autreVerrou, Empreinte.de(coffre))), "ecrits", coffre.id))
        assertEquals(coffre.lock, app.repository.find(coffre.id)!!.lock)
        assertEquals(coffre.id, app.repository.find(secrete.id)!!.lockOwnerId)
    }

    @Test
    fun `sortir une note du coffre en gardant sa protection est refuse`() {
        val (_, coffre, secrete) = coffre("secret")
        val dehors = secrete.copy(parentId = null)
        assertEquals(409, statutDe(appliquer(ecrire(dehors, Empreinte.de(secrete))), "ecrits", secrete.id))
        assertEquals(coffre.id, app.repository.find(secrete.id)!!.parentId)
    }

    @Test
    fun `lever la protection exige de reecrire tout le contenu dans la meme requete`() {
        val (_, coffre, secrete) = coffre("secret")
        val dossierLibre = coffre.copy(lock = null, lockOwnerId = null)
        val noteLibre = secrete.copy(lockOwnerId = null, encrypted = null,
            blocks = listOf(Block(id = "b1", text = "désormais en clair")))

        // Requête partielle : l'écriture de la note est en conflit (empreinte périmée), donc le
        // dossier ne peut pas perdre son verrou non plus.
        val partielle = appliquer(deuxEcritures(dossierLibre, Empreinte.de(coffre), noteLibre, "0".repeat(64)))
        assertEquals(409, statutDe(partielle, "ecrits", secrete.id))
        assertEquals(409, statutDe(partielle, "ecrits", coffre.id))
        assertNotNull(app.repository.find(coffre.id)!!.lock)
        assertNotNull(app.repository.find(secrete.id)!!.encrypted)

        // Tout réécrit ensemble : accepté.
        val complete = appliquer(deuxEcritures(dossierLibre, Empreinte.de(coffre), noteLibre, Empreinte.de(secrete)))
        assertEquals(200, statutDe(complete, "ecrits", coffre.id))
        assertEquals(200, statutDe(complete, "ecrits", secrete.id))
        assertNull(app.repository.find(coffre.id)!!.lock)
        assertEquals("désormais en clair", app.repository.find(secrete.id)!!.blocks.single().text)
    }

    /** Mot de passe changé sur le PC : dossier et contenu réécrits ensemble, coffre resté ouvert ici. */
    @Test
    fun `mot de passe change sur le PC, coffre reste ouvert sur le telephone, tout est admis`() {
        val (ancienneCle, coffre, secrete) = coffre("secret")
        app.access.open(coffre.id, ancienneCle)
        val (verrou, cle) = Crypto.createLock("nouveau-mot-de-passe")
        val dossier = coffre.copy(lock = verrou)
        val note = secrete.copy(encrypted = app.access.encodeBlocks(cle, listOf(Block(id = "b1", text = "rechiffré"))))

        val reponse = appliquer(deuxEcritures(dossier, Empreinte.de(coffre), note, Empreinte.de(secrete)))
        assertEquals("$reponse", 200, statutDe(reponse, "ecrits", coffre.id))
        assertEquals(200, statutDe(reponse, "ecrits", secrete.id))
        assertTrue("L'ancienne clé ne vaut plus rien : le coffre est refermé", app.access.isLocked(app.repository.find(secrete.id)!!))
        app.access.open(coffre.id, Crypto.verify(app.repository.find(coffre.id)!!.lock!!, "nouveau-mot-de-passe")!!)
        assertEquals("rechiffré", app.access.blocksOf(app.repository.find(secrete.id)!!)!!.single().text)
    }

    /** Mot de passe changé sur le PC, dossier touché ici entre-temps : ses notes gardent la clé qu'il a ici. */
    @Test
    fun `dossier protege refuse, ses notes rechiffrees le sont aussi`() {
        val (ancienneCle, coffre, secrete) = coffre("secret")
        val (verrou, cle) = Crypto.createLock("nouveau-mot-de-passe")
        val note = secrete.copy(encrypted = app.access.encodeBlocks(cle, listOf(Block(id = "b1", text = "rechiffré"))))
        app.repository.updateItem(coffre.id) { it.copy(title = "Renommé ici") }

        val reponse = appliquer(deuxEcritures(coffre.copy(lock = verrou), Empreinte.de(coffre), note, Empreinte.de(secrete)))
        assertEquals("$reponse", 409, statutDe(reponse, "ecrits", coffre.id))
        assertEquals("$reponse", 409, statutDe(reponse, "ecrits", secrete.id))
        app.access.open(coffre.id, ancienneCle)
        assertEquals("secret", app.access.blocksOf(app.repository.find(secrete.id)!!)?.single()?.text)
    }

    /** Un réglage du coffre changé sur le PC (se reverrouiller en quittant) : le mot de passe, donc la clé, reste. */
    @Test
    fun `un reglage du verrou change sans son mot de passe est admis et laisse le coffre ouvert`() {
        val (cle, coffre, secrete) = coffre("secret")
        app.access.open(coffre.id, cle)
        val regle = coffre.copy(lock = coffre.lock!!.copy(autoRelock = true))
        val reponse = appliquer(ecrire(regle, Empreinte.de(coffre)))
        assertEquals("$reponse", 200, statutDe(reponse, "ecrits", coffre.id))
        assertTrue(app.repository.find(coffre.id)!!.lock!!.autoRelock)
        assertEquals("secret", app.access.blocksOf(app.repository.find(secrete.id)!!)?.single()?.text)
    }

    // ------------------------------------------------------------ téléphone plein

    @Test
    fun `telephone plein, la synchronisation n'annonce ni ecriture ni etat, et garde les images`() {
        val photo = com.note36.app.data.ImageRef(id = "photo-essai", key = Crypto.b64(ByteArray(32)))
        ImageStore.fichier(app, photo.id).writeText("chiffré")
        val note = creerNote("Album", "")
        app.repository.updateItem(note.id) { it.copy(blocks = listOf(Block(id = "i", type = BlockType.IMAGE, image = photo)), imageIds = listOf(photo.id)) }
        assertTrue(app.repository.ecrireMaintenant())
        val actuelle = app.repository.find(note.id)!!
        val sansPhoto = actuelle.copy(blocks = listOf(Block(id = "b", text = "sans photo")), imageIds = emptyList(), updatedAt = actuelle.updatedAt + 1)

        val fichier = java.io.File(app.filesDir, "36note.json")
        fichier.delete()
        fichier.mkdirs()
        java.io.File(fichier, "occupe").writeText("x")
        try {
            val (statut, corps) = post("/api/sync/appliquer", ecrire(sansPhoto, Empreinte.de(actuelle)))
            assertEquals(corps, 507, statut)
            assertEquals("Un état qui n'est que dans la mémoire ne s'annonce pas", 507, get("/api/sync/etat").first)
            assertTrue("Le fichier des notes cite encore cette image", ImageStore.fichier(app, photo.id).exists())
        } finally {
            fichier.deleteRecursively()
        }
        val (statut, corps) = get("/api/sync/etat")
        assertEquals(200, statut)
        assertTrue(corps.contains(Empreinte.de(app.repository.find(note.id)!!)))
        assertTrue(fichier.readText().contains("sans photo"))
    }

    /** Refaite telle quelle, la requête ne porte plus la photo : le ménage oublié ne se rattrapait jamais. */
    @Test
    fun `telephone plein, les photos retirees partent quand l'ecriture passe`() {
        fun album(): Pair<Item, java.io.File> {
            val photo = com.note36.app.data.ImageRef(id = "photo-" + java.util.UUID.randomUUID(), key = Crypto.b64(ByteArray(32)))
            val fichier = ImageStore.fichier(app, photo.id).apply { writeText("chiffré") }
            val note = creerNote("Album", "")
            app.repository.updateItem(note.id) { it.copy(blocks = listOf(Block(id = "i", type = BlockType.IMAGE, image = photo)), imageIds = listOf(photo.id)) }
            return app.repository.find(note.id)!! to fichier
        }
        fun sansPhoto(item: Item) = item.copy(blocks = listOf(Block(id = "b", text = "sans photo")), imageIds = emptyList(), updatedAt = item.updatedAt + 1)
        val (refaite, photoRefaite) = album()
        val (vue, photoVue) = album()
        assertTrue(app.repository.ecrireMaintenant())

        val fichier = java.io.File(app.filesDir, "36note.json")
        fun remplir() {
            fichier.delete()
            fichier.mkdirs()
            java.io.File(fichier, "occupe").writeText("x")
        }
        try {
            // Le PC refait la même requête : son élément est déjà là.
            remplir()
            val requete = ecrire(sansPhoto(refaite), Empreinte.de(refaite))
            assertEquals(507, post("/api/sync/appliquer", requete).first)
            fichier.deleteRecursively()
            appliquer(requete)
            assertFalse("Plus aucune note ne cite cette photo", photoRefaite.exists())

            // Ou bien il relit d'abord l'état, et n'a plus rien à envoyer.
            remplir()
            assertEquals(507, post("/api/sync/appliquer", ecrire(sansPhoto(vue), Empreinte.de(vue))).first)
            fichier.deleteRecursively()
            assertEquals(200, get("/api/sync/etat").first)
            assertFalse("Plus aucune note ne cite cette photo", photoVue.exists())
        } finally {
            fichier.deleteRecursively()
        }
    }

    @Test
    fun `telephone plein, un etat deja enregistre s'annonce quand meme`() {
        creerNote("Journal", "texte")
        assertTrue(app.repository.ecrireMaintenant())
        // Le fichier des notes reste, mais une nouvelle écriture échouerait.
        val fichier = java.io.File(app.filesDir, "36note.json")
        val contenu = fichier.readText()
        fichier.delete()
        fichier.mkdirs()
        java.io.File(fichier, "occupe").writeText(contenu)
        try {
            assertEquals("Rien n'a changé depuis la dernière écriture", 200, get("/api/sync/etat").first)
        } finally {
            fichier.deleteRecursively()
        }
    }

    @Test
    fun `une note chiffree creee dans le coffre est acceptee`() {
        val (cle, coffre, _) = coffre("secret")
        val nouvelle = Item(id = "nouvelle-secrete", parentId = coffre.id, title = "Autre", lockOwnerId = coffre.id,
            encrypted = app.access.encodeBlocks(cle, listOf(Block(id = "b1", text = "chiffré par le PC"))))
        assertEquals(200, statutDe(appliquer(ecrire(nouvelle, null)), "ecrits", nouvelle.id))
        assertTrue(app.access.isLocked(app.repository.find(nouvelle.id)!!))
    }

    @Test
    fun `le corps de 32 Mo n est reserve qu aux connexions admises`() {
        val boucle = InetAddress.getByName("127.0.0.1")
        val reseau = InetAddress.getByName("192.168.1.20")
        assertTrue(routeur.grosCorpsSyncAdmis(boucle, mapOf("x-36-jeton" to jeton)))
        assertFalse(routeur.grosCorpsSyncAdmis(boucle, emptyMap()))
        assertFalse(routeur.grosCorpsSyncAdmis(reseau, mapOf("x-36-jeton" to jeton)))
        app.settings.setSyncReseau(true)
        assertTrue(routeur.grosCorpsSyncAdmis(reseau, mapOf("x-36-jeton" to jeton)))
        assertFalse(routeur.grosCorpsSyncAdmis(reseau, mapOf("x-36-jeton" to "invente")))
    }

    @Test
    fun `une note chiffree venue du PC remplace la forme stockee et oublie le cache`() {
        val (cle, coffre, secrete) = coffre("ancien secret")
        app.access.open(coffre.id, cle)
        assertEquals("ancien secret", app.access.blocksOf(app.repository.find(secrete.id)!!)!!.single().text)
        val stockee = app.repository.find(secrete.id)!!
        val remplacee = stockee.copy(
            encrypted = app.access.encodeBlocks(cle, listOf(Block(id = "b1", text = "nouveau secret"))),
            updatedAt = stockee.updatedAt + 1
        )
        assertEquals(200, statutDe(appliquer(ecrire(remplacee, Empreinte.de(stockee))), "ecrits", secrete.id))
        assertEquals("nouveau secret", app.access.blocksOf(app.repository.find(secrete.id)!!)!!.single().text)
    }

    @Test
    fun `images posees ou remplacees seulement si un element ecrit les cite`() {
        // Chiffrées avec la clé du bloc : la rotation est un vrai changement de contenu (deux
        // images illisibles, la locale resterait, D-037 du dépôt Windows).
        val cle = Crypto.keyFromBytes(ByteArray(32))
        val contenu = Crypto.encrypt(cle, "image".toByteArray())
        val autre = Crypto.encrypt(cle, "image tournée".toByteArray())
        val note = Item(id = "album", title = "Album", imageIds = listOf("img-sync-1"),
            blocks = listOf(Block(id = "b1", type = BlockType.IMAGE,
                image = com.note36.app.data.ImageRef(id = "img-sync-1", key = Crypto.b64(ByteArray(32))))))
        val pose = appliquer(ecrire(note, null, images = mapOf("img-sync-1" to contenu, "img-intrus" to contenu)))
        assertEquals(200, statutDe(pose, "images", "img-sync-1"))
        assertEquals(409, statutDe(pose, "images", "img-intrus"))
        assertEquals(contenu, ImageStore.lireChiffre(app, "img-sync-1"))
        assertNull(ImageStore.lireChiffre(app, "img-intrus"))

        // Rotation faite sur le PC : même identifiant, nouveau contenu, version augmentée.
        val tournee = note.copy(blocks = note.blocks.map { it.copy(image = it.image!!.copy(version = 2)) })
        val remplacement = appliquer(ecrire(tournee, Empreinte.de(note), images = mapOf("img-sync-1" to autre)))
        assertEquals(200, statutDe(remplacement, "images", "img-sync-1"))
        assertEquals(autre, ImageStore.lireChiffre(app, "img-sync-1"))
        assertEquals(400, statutDe(appliquer(ecrire(tournee, null, images = mapOf("img-sync-1" to "court"))), "images", "img-sync-1"))

        // Suppression de la seule note qui la cite : le fichier part aussi.
        appliquer(supprimer(note.id, Empreinte.de(app.repository.find(note.id)!!)))
        assertNull(ImageStore.lireChiffre(app, "img-sync-1"))
    }

    @Test
    fun `image impossible a ecrire, ni note ni image, la synchro suivante apporte les deux`() {
        val cle = Crypto.keyFromBytes(ByteArray(32) { 7 })
        val contenu = Crypto.encrypt(cle, "image du PC".toByteArray())
        val note = Item(id = "avec-image", title = "Avec image", imageIds = listOf("img-sync-4"),
            blocks = listOf(Block(id = "b1", type = BlockType.IMAGE,
                image = com.note36.app.data.ImageRef(id = "img-sync-4", key = Crypto.b64(ByteArray(32) { 7 })))))
        val voisine = Item(id = "sans-image", title = "Sans image", blocks = listOf(Block(id = "b1", text = "texte")))
        // Échec simulé : le dossier des images remplacé par un fichier, aucune écriture possible.
        val dossier = ImageStore.fichier(app, "img-sync-4").parentFile!!
        dossier.deleteRecursively()
        dossier.writeText("bouchon")
        val corps = deuxEcritures(note, null, voisine, null).dropLast(1) + ",\"images\":{\"img-sync-4\":\"$contenu\"}}"
        val echec = appliquer(corps)
        assertEquals(500, statutDe(echec, "ecrits", note.id))
        assertEquals(500, statutDe(echec, "images", "img-sync-4"))
        assertNull(app.repository.find(note.id))
        // L'élément sans image, lui, est écrit.
        assertEquals(200, statutDe(echec, "ecrits", voisine.id))
        assertNotNull(app.repository.find(voisine.id))

        dossier.delete()
        dossier.mkdirs()
        val reprise = appliquer(ecrire(note, null, images = mapOf("img-sync-4" to contenu)))
        assertEquals(200, statutDe(reprise, "ecrits", note.id))
        assertEquals(200, statutDe(reprise, "images", "img-sync-4"))
        assertNotNull(app.repository.find(note.id))
        assertEquals(contenu, ImageStore.lireChiffre(app, "img-sync-4"))
    }

    @Test
    fun `image nouvelle d un element refuse, retiree aussitot`() {
        val cle = Crypto.keyFromBytes(ByteArray(32) { 8 })
        val contenu = Crypto.encrypt(cle, "image refusée".toByteArray())
        // Le téléphone a déjà un élément de cet identifiant : la création venue du PC est un 409.
        app.repository.upsert(Item(id = "deja-la", title = "Déjà là", blocks = listOf(Block(id = "b1", text = "x"))))
        val note = Item(id = "deja-la", title = "Du PC", imageIds = listOf("img-sync-5"),
            blocks = listOf(Block(id = "b1", type = BlockType.IMAGE,
                image = com.note36.app.data.ImageRef(id = "img-sync-5", key = Crypto.b64(ByteArray(32) { 8 })))))
        val r = appliquer(ecrire(note, null, images = mapOf("img-sync-5" to contenu)))
        assertEquals(409, statutDe(r, "ecrits", note.id))
        assertEquals(409, statutDe(r, "images", "img-sync-5"))
        assertNull(ImageStore.lireChiffre(app, "img-sync-5"))
        assertFalse(ImageStore.fichier(app, "img-sync-5").exists())
    }

    /**
     * FR-114 (revue de FR-112) : la mutation elle-même échoue (exception sous le verrou, après la
     * pose des images nouvelles) : rien n'est écrit, et l'image nouvelle est effacée — aucune
     * orpheline. Échec simulé : le coffre est « ouvert » avec une clé AES invalide, si bien que
     * chiffrer la note en clair qui y arrive lève une exception au milieu de la mutation.
     */
    @Test
    fun `mutation en echec, les images nouvelles sont effacees`() {
        val (cleCoffre, coffre, _) = coffre("secret")
        app.access.open(coffre.id, Crypto.keyFromBytes(ByteArray(5) { 1 }))
        val cle = Crypto.keyFromBytes(ByteArray(32) { 9 })
        val contenu = Crypto.encrypt(cle, "image perdue".toByteArray())
        val note = Item(id = "en-echec", parentId = coffre.id, title = "Avec image", imageIds = listOf("img-sync-6"),
            blocks = listOf(Block(id = "b1", type = BlockType.IMAGE,
                image = com.note36.app.data.ImageRef(id = "img-sync-6", key = Crypto.b64(ByteArray(32) { 9 })))))
        val avant = app.repository.items.value
        val dossierImages = ImageStore.fichier(app, "img-sync-6").parentFile!!
        val fichiersAvant = dossierImages.listFiles()?.map { it.name }?.toSet().orEmpty()

        val (statut, _) = post("/api/sync/appliquer", ecrire(note, null, images = mapOf("img-sync-6" to contenu)))
        assertEquals(500, statut)
        // Rien n'est écrit…
        assertNull(app.repository.find(note.id))
        assertEquals(avant, app.repository.items.value)
        // … et l'image posée avant la mutation est effacée, sans fichier temporaire laissé.
        assertNull(ImageStore.lireChiffre(app, "img-sync-6"))
        assertFalse(ImageStore.fichier(app, "img-sync-6").exists())
        assertEquals(fichiersAvant, dossierImages.listFiles()?.map { it.name }?.toSet().orEmpty())

        // Témoin : avec la vraie clé, la même requête passe et l'image reste.
        app.access.closeAll()
        app.access.open(coffre.id, cleCoffre)
        val reprise = appliquer(ecrire(note, null, images = mapOf("img-sync-6" to contenu)))
        assertEquals(200, statutDe(reprise, "ecrits", note.id))
        assertEquals(200, statutDe(reprise, "images", "img-sync-6"))
        assertEquals(contenu, ImageStore.lireChiffre(app, "img-sync-6"))
    }

    @Test
    fun `image remplacee seulement si son contenu dechiffre change`() {
        val octetsCle = ByteArray(32) { 3 }
        val cle = Crypto.keyFromBytes(octetsCle)
        val note = Item(id = "photo", title = "Photo", imageIds = listOf("img-sync-2"),
            blocks = listOf(Block(id = "b1", type = BlockType.IMAGE,
                image = com.note36.app.data.ImageRef(id = "img-sync-2", key = Crypto.b64(octetsCle)))))
        val origine = Crypto.encrypt(cle, "image d'origine".toByteArray())
        appliquer(ecrire(note, null, images = mapOf("img-sync-2" to origine)))
        assertEquals(origine, ImageStore.lireChiffre(app, "img-sync-2"))

        // Même contenu rechiffré : le fichier n'est pas réécrit.
        val renommee = note.copy(title = "Photo renommée")
        val rechiffre = Crypto.encrypt(cle, "image d'origine".toByteArray())
        val r1 = appliquer(ecrire(renommee, Empreinte.de(app.repository.find("photo")!!), images = mapOf("img-sync-2" to rechiffre)))
        assertEquals(200, statutDe(r1, "images", "img-sync-2"))
        assertEquals(origine, ImageStore.lireChiffre(app, "img-sync-2"))

        // Illisible avec la clé du bloc : refusée, l'image lisible reste.
        val etrangere = Crypto.encrypt(Crypto.keyFromBytes(ByteArray(32) { 9 }), "autre".toByteArray())
        val encore = renommee.copy(title = "Photo")
        val r2 = appliquer(ecrire(encore, Empreinte.de(app.repository.find("photo")!!), images = mapOf("img-sync-2" to etrangere)))
        assertEquals(409, statutDe(r2, "images", "img-sync-2"))
        assertEquals(origine, ImageStore.lireChiffre(app, "img-sync-2"))

        // Contenu réellement changé : remplacée.
        val tournee = Crypto.encrypt(cle, "image tournée".toByteArray())
        val r3 = appliquer(ecrire(renommee, Empreinte.de(app.repository.find("photo")!!), images = mapOf("img-sync-2" to tournee)))
        assertEquals(200, statutDe(r3, "images", "img-sync-2"))
        assertEquals(tournee, ImageStore.lireChiffre(app, "img-sync-2"))
    }

    @Test
    fun `deux images illisibles avec la cle du bloc, la locale est gardee`() {
        val octetsCle = ByteArray(32) { 4 }
        val note = Item(id = "photo-2", title = "Photo", imageIds = listOf("img-sync-3"),
            blocks = listOf(Block(id = "b1", type = BlockType.IMAGE,
                image = com.note36.app.data.ImageRef(id = "img-sync-3", key = Crypto.b64(octetsCle)))))
        val locale = Crypto.encrypt(Crypto.keyFromBytes(ByteArray(32) { 5 }), "locale".toByteArray())
        appliquer(ecrire(note, null, images = mapOf("img-sync-3" to locale)))
        assertEquals(locale, ImageStore.lireChiffre(app, "img-sync-3"))

        val recue = Crypto.encrypt(Crypto.keyFromBytes(ByteArray(32) { 6 }), "reçue".toByteArray())
        val renommee = note.copy(title = "Photo renommée")
        val r = appliquer(ecrire(renommee, Empreinte.de(app.repository.find("photo-2")!!), images = mapOf("img-sync-3" to recue)))
        assertEquals(200, statutDe(r, "images", "img-sync-3"))
        assertEquals(locale, ImageStore.lireChiffre(app, "img-sync-3"))
    }

    @Test
    fun `requetes mal formees refusees en bloc`() {
        assertEquals(400, post("/api/sync/appliquer", "[1,2]").first)
        assertEquals(400, post("/api/sync/appliquer", """{"ecrire":{}}""").first)
        val item = """{"id":"a-1","title":"A"}"""
        assertEquals(400, post("/api/sync/appliquer", """{"ecrire":[{"item":$item},{"item":$item}]}""").first)
        assertEquals(400, post("/api/sync/appliquer", """{"supprimer":[{"id":"a-1"}]}""").first)
        assertEquals(400, post("/api/sync/appliquer", """{"ecrire":[{"item":$item,"empreinteAttendue":"ABC"}]}""").first)
        val beaucoup = (1..501).joinToString(",") { "\"id-$it\"" }
        assertEquals(400, post("/api/sync/lire", """{"ids":[$beaucoup]}""").first)
    }

    // ------------------------------------------------------------ outils

    private fun ecrire(item: Item, attendue: String?, images: Map<String, String> = emptyMap()): String {
        val texte = app.repository.json.encodeToString(Item.serializer(), item)
        val empreinte = attendue?.let { "\"$it\"" } ?: "null"
        val imagesTexte = images.entries.joinToString(",") { (id, contenu) -> "\"$id\":\"$contenu\"" }
        return """{"ecrire":[{"item":$texte,"empreinteAttendue":$empreinte}],"images":{$imagesTexte}}"""
    }

    private fun deuxEcritures(a: Item, attenduA: String?, b: Item, attenduB: String?): String {
        fun entree(item: Item, attendue: String?): String {
            val texte = app.repository.json.encodeToString(Item.serializer(), item)
            val empreinte = attendue?.let { "\"$it\"" } ?: "null"
            return """{"item":$texte,"empreinteAttendue":$empreinte}"""
        }
        return """{"ecrire":[${entree(a, attenduA)},${entree(b, attenduB)}]}"""
    }

    private fun supprimerEntree(id: String) =
        """{"id":"$id","empreinteAttendue":"${Empreinte.de(app.repository.find(id)!!)}"}"""

    private fun supprimer(id: String, attendue: String) =
        """{"supprimer":[{"id":"$id","empreinteAttendue":"$attendue"}]}"""

    private fun appliquer(corps: String): JsonObject {
        val (statut, texte) = post("/api/sync/appliquer", corps)
        assertEquals(texte, 200, statut)
        return lecteur.parseToJsonElement(texte).jsonObject
    }

    private fun statutDe(reponse: JsonObject, liste: String, id: String): Int =
        reponse.getValue(liste).jsonArray.map { it.jsonObject }
            .first { it.getValue("id").jsonPrimitive.content == id }
            .getValue("statut").jsonPrimitive.int

    private fun creerNote(titre: String, texte: String, parent: String? = null): Item {
        val item = Item(parentId = parent, type = ItemType.NOTE, title = titre, createdAt = 1, updatedAt = 1,
            blocks = listOf(Block(type = BlockType.TEXT, text = texte)))
        app.repository.upsert(item)
        return item
    }

    private fun creerDossier(titre: String): Item {
        val item = Item(type = ItemType.FOLDER, title = titre, createdAt = 1, updatedAt = 1)
        app.repository.upsert(item)
        return item
    }

    /** Un dossier protégé et sa note chiffrée, refermés ; rend aussi la clé. */
    private fun coffre(secret: String): Triple<javax.crypto.SecretKey, Item, Item> {
        val (info, cle) = Crypto.createLock("motdepasse36")
        val dossier = creerDossier("Coffre")
        app.repository.updateItem(dossier.id) { it.copy(lock = info, lockOwnerId = dossier.id) }
        val note = creerNote("Secret", "", parent = dossier.id)
        app.repository.updateItem(note.id) {
            it.copy(lockOwnerId = dossier.id, blocks = emptyList(),
                encrypted = app.access.encodeBlocks(cle, listOf(Block(id = "b1", text = secret))))
        }
        app.access.closeAll()
        return Triple(cle, app.repository.find(dossier.id)!!, app.repository.find(note.id)!!)
    }

    private fun get(chemin: String, avecJeton: Boolean = true): Pair<Int, String> {
        val connexion = URL("http://127.0.0.1:$port$chemin").openConnection() as HttpURLConnection
        if (avecJeton) connexion.setRequestProperty("X-36-Jeton", jeton)
        return lire(connexion)
    }

    private fun post(chemin: String, corps: String, type: String = "application/json", avecJeton: Boolean = true): Pair<Int, String> {
        val connexion = URL("http://127.0.0.1:$port$chemin").openConnection() as HttpURLConnection
        connexion.requestMethod = "POST"
        connexion.doOutput = true
        connexion.setRequestProperty("Content-Type", type)
        if (avecJeton) connexion.setRequestProperty("X-36-Jeton", jeton)
        val octets = corps.toByteArray(Charsets.UTF_8)
        connexion.setRequestProperty("Content-Length", octets.size.toString())
        DataOutputStream(connexion.outputStream).use { it.write(octets) }
        return lire(connexion)
    }

    private fun lire(connexion: HttpURLConnection): Pair<Int, String> {
        val statut = connexion.responseCode
        val flux = if (statut in 200..299) connexion.inputStream else connexion.errorStream
        val texte = flux?.use { String(it.readBytes(), Charsets.UTF_8) }.orEmpty()
        connexion.disconnect()
        return statut to texte
    }
}
