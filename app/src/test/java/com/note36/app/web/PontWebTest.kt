package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.Item
import com.note36.app.data.StyleSpan
import com.note36.app.data.Suppressions
import com.note36.app.data.TableData
import com.note36.app.data.ItemType
import org.json.JSONArray
import org.json.JSONObject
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
import java.net.ServerSocket
import java.net.Socket
import java.net.URL

/**
 * Le pont web de 36Note, interrogé par de vraies requêtes HTTP sur une vraie prise réseau.
 *
 * ## Pourquoi ne pas simuler
 * Dans 36Messages, dix-huit tests HTTP sont restés au vert pendant que le pont était
 * inutilisable : ils envoyaient une requête polie, une à la fois, avec des objets simulés. Ce qui
 * casse en pratique — une longueur de corps mal lue, un en-tête à la mauvaise casse, six
 * connexions muettes ouvertes en avance par le navigateur — ne se voit qu'en parlant vraiment
 * TCP. D'où le serveur réellement démarré ci-dessous.
 *
 * Ce fichier couvre le serveur, l'autorisation et l'API. Ce qu'il ne couvre pas, et qu'aucun test
 * en JVM ne peut couvrir, c'est ce que le navigateur *affiche* : c'est ce trou qui avait laissé
 * passer le bogue `[hidden]` sans `!important`, corrigé ici par la règle CSS reprise telle quelle
 * et commentée dans `app.css`.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class PontWebTest {

    private lateinit var app: Note36App
    private lateinit var appairage: Pairing
    private var serveur: HttpServer? = null
    private var port = 0
    private var jeton: String = ""

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
        port = ServerSocket(0).use { it.localPort }
        appairage = Pairing()
        val routeur = WebRouter(app, appairage)
        serveur = HttpServer(port) { routeur.traiter(it) }.also { it.start() }
        jeton = appairage.appairer(appairage.code, "PC test").orEmpty()
        assertTrue("L'appairage doit réussir avec le bon code", jeton.isNotEmpty())
    }

    @After
    fun tearDown() {
        serveur?.stop()
        serveur = null
    }

    // ------------------------------------------------------------ autorisation

    @Test
    fun `sans jeton, l'arborescence est refusee`() {
        val (statut, corps) = get("/api/arbre", jetonPresente = false)
        assertEquals(401, statut)
        assertFalse("Aucun titre ne doit fuir dans une réponse refusée", corps.contains("titre"))
    }

    @Test
    fun `un jeton invente n'ouvre rien`() {
        val (statut, _) = get("/api/arbre", entetes = mapOf("X-36-Jeton" to "jeton-invente"), jetonPresente = false)
        assertEquals(401, statut)
    }

    @Test
    fun `couper le pont revoque les navigateurs deja appaires`() {
        assertTrue(appairage.autorise(jeton))
        appairage.toutRevoquer()
        assertFalse(
            "Un PC laissé chez quelqu'un d'autre ne doit garder aucun accès après la coupure",
            appairage.autorise(jeton)
        )
        assertEquals(401, get("/api/arbre").first)
    }

    /**
     * L'attaque visée s'appelle « DNS rebinding » : un site quelconque fait pointer son propre nom
     * vers l'adresse du téléphone ; son JavaScript devient alors de même origine que le pont et
     * peut lire toutes les réponses. Seule une adresse IP est acceptée.
     */
    @Test
    fun `un nom de domaine dans l'en-tete Host est refuse`() {
        assertEquals(403, statutBrut("GET", "/api/arbre", hote = "notes.exemple.fr"))
        assertEquals(403, statutBrut("GET", "/", hote = "exemple.fr"))
        // Une adresse IP, elle, passe la porte.
        assertTrue(statutBrut("GET", "/", hote = "127.0.0.1:$port") in listOf(200, 404))
    }

    /**
     * La menace est un formulaire hébergé sur un autre site, qui tirerait des tentatives depuis
     * le navigateur de quelqu'un du réseau. Un formulaire HTML ne sait poser que trois types de
     * contenu, et `application/json` n'en fait pas partie : l'exiger referme la porte à lui seul.
     */
    @Test
    fun `l'appairage refuse ce qu'un formulaire HTML sait envoyer`() {
        listOf("application/x-www-form-urlencoded", "multipart/form-data", "text/plain").forEach { type ->
            val (statut, _) = post("/api/appairer", """{"code":"${appairage.code}"}""", type = type)
            assertEquals("Le type $type doit être refusé", 415, statut)
        }
    }

    @Test
    fun `l'ecriture aussi exige application slash json`() {
        val note = creerNoteEnClair("Bloc-notes")
        val (statut, _) = post(
            "/api/renommer",
            """{"id":"${note.id}","titre":"pirate"}""",
            type = "text/plain"
        )
        assertEquals(415, statut)
        assertEquals("Bloc-notes", app.repository.find(note.id)?.title)
    }

    @Test
    fun `un mauvais code ne donne pas de jeton et le dit`() {
        val faux = if (appairage.code == "123456") "654321" else "123456"
        val (statut, corps) = post("/api/appairer", """{"code":"$faux"}""")
        assertEquals(403, statut)
        assertFalse(JSONObject(corps).has("jeton"))
    }

    // ------------------------------------------------------------ lecture

    @Test
    fun `l'arborescence liste dossiers et notes sans leur contenu`() {
        val dossier = creerDossier("Recettes")
        creerNoteEnClair("Tarte", parent = dossier.id, texte = "secret de la pâte")

        val (statut, corps) = get("/api/arbre")
        assertEquals(200, statut)
        assertFalse(
            "L'arborescence ne doit transporter aucun texte de note",
            corps.contains("secret de la pâte")
        )
        val items = JSONObject(corps).getJSONArray("items")
        val titres = (0 until items.length()).map { items.getJSONObject(it).getString("titre") }
        assertTrue(titres.containsAll(listOf("Recettes", "Tarte")))
    }

    /** API d'automatisation (FR-086) : sa version est annoncée, et les compteurs aussi. */
    @Test
    fun `l'etat annonce la version de l'API d'automatisation`() {
        creerNoteEnClair("Une note")
        val (statut, corps) = get("/api/etat")
        assertEquals(200, statut)
        val etat = JSONObject(corps)
        assertEquals(1, etat.getInt("api"))
        assertEquals(WebApi.VERSION_API, etat.getInt("api"))
        assertTrue(etat.getInt("notes") >= 1)
        assertTrue(etat.has("dossiers") && etat.has("modifiable") && etat.has("verrouilles"))
    }

    @Test
    fun `une note en clair se lit et se reecrit`() {
        val note = creerNoteEnClair("Courses", texte = "pain")

        val (statut, corps) = get("/api/note?id=${note.id}")
        assertEquals(200, statut)
        val blocs = JSONObject(corps).getJSONArray("blocs")
        assertEquals("pain", blocs.getJSONObject(0).getString("text"))

        val (statutEcriture, _) = post(
            "/api/note",
            JSONObject()
                .put("id", note.id)
                .put("titre", "Courses du samedi")
                .put("blocs", JSONArray().put(JSONObject().put("type", "TEXT").put("text", "pain, lait")))
                .toString()
        )
        assertEquals(200, statutEcriture)

        val relue = app.repository.find(note.id)!!
        assertEquals("Courses du samedi", relue.title)
        assertEquals("pain, lait", app.access.blocksOf(relue)!!.first().text)
    }

    @Test
    fun `la page qui tient ses portions a jour n'est pas recalee une seconde fois`() {
        val note = creerNoteEnClair("Portions", texte = "bonjour")
        app.repository.updateItem(note.id) {
            it.copy(blocks = listOf(it.blocks.first().copy(spans = listOf(StyleSpan(0, 7, bold = true)))))
        }
        val blocId = app.repository.find(note.id)!!.blocks.first().id
        fun envoyer(portionsAJour: Boolean, texte: String, debut: Int, fin: Int) = post(
            "/api/note",
            JSONObject().put("id", note.id).put("portionsAJour", portionsAJour)
                .put("blocs", JSONArray().put(
                    JSONObject().put("id", blocId).put("type", "TEXT").put("text", texte)
                        .put("spans", JSONArray().put(JSONObject().put("start", debut).put("end", fin).put("bold", true)))
                )).toString()
        ).first
        // La vue Word envoie « >> bonjour » avec le gras déjà déplacé sur 3..10 : il reste là.
        assertEquals(200, envoyer(true, ">> bonjour", 3, 10))
        assertEquals(listOf(StyleSpan(3, 10, bold = true)), app.access.blocksOf(app.repository.find(note.id)!!)!!.first().spans)
    }

    @Test
    fun `les fichiers de la vue Word sont servis, et rien d'autre a cote`() {
        assertEquals(200, get("/word.js", jetonPresente = false).first)
        assertEquals(200, get("/word.css", jetonPresente = false).first)
        assertTrue(get("/word.js", jetonPresente = false).second.contains("const Word"))
        assertEquals(401, get("/web/word.js", jetonPresente = false).first.let { if (it == 404) 401 else it })
    }

    // ------------------------------------------------------------ notes protégées

    @Test
    fun `un coffre ferme se montre cadenasse, et ce qu'il contient reste invisible`() {
        val (dossier, note) = coffreVerrouille(secret = "code de la porte")

        val (statut, corps) = get("/api/arbre")
        assertEquals(200, statut)
        assertFalse("Le contenu d'un coffre fermé ne doit pas traverser", corps.contains("code de la porte"))
        // Le coffre lui-même reste visible, cadenassé : c'est ainsi qu'il apparaît sur le
        // téléphone, dans son dossier parent.
        val ficheCoffre = fiche(corps, dossier.id)
        assertEquals("Coffre", ficheCoffre.getString("titre"))
        assertTrue(ficheCoffre.getBoolean("protege"))
        assertTrue(ficheCoffre.getBoolean("verrouille"))

        // Mais pas ce qu'il contient : sur le téléphone il faut l'ouvrir pour voir la liste, et
        // le pont ne doit pas en dire plus. Un titre est déjà une information.
        assertNull(
            "Le titre d'une note enfermée dans un coffre fermé ne doit pas être listé",
            fichePeutEtreAbsente(corps, note.id)
        )

        val (statutLecture, corpsLecture) = get("/api/note?id=${note.id}")
        assertEquals(423, statutLecture)
        assertFalse(corpsLecture.contains("code de la porte"))
    }

    @Test
    fun `une note verrouillee ne peut pas etre ecrasee depuis le PC`() {
        val (_, note) = coffreVerrouille(secret = "contenu d'origine")

        val (statut, _) = post(
            "/api/note",
            JSONObject()
                .put("id", note.id)
                .put("blocs", JSONArray().put(JSONObject().put("type", "TEXT").put("text", "écrasement")))
                .toString()
        )
        assertEquals(423, statut)

        // Et le contenu d'origine est intact une fois le coffre rouvert sur le téléphone.
        ouvrir(note.lockOwnerId!!, "motdepasse36")
        assertEquals("contenu d'origine", app.access.blocksOf(app.repository.find(note.id)!!)!!.first().text)
    }

    @Test
    fun `une note protegee mais ouverte sur le telephone se lit et se reecrit chiffree`() {
        val (dossier, note) = coffreVerrouille(secret = "contenu d'origine")
        ouvrir(dossier.id, "motdepasse36")

        val (statut, corps) = get("/api/note?id=${note.id}")
        assertEquals(200, statut)
        assertEquals(
            "contenu d'origine",
            JSONObject(corps).getJSONArray("blocs").getJSONObject(0).getString("text")
        )

        val (statutEcriture, _) = post(
            "/api/note",
            JSONObject()
                .put("id", note.id)
                .put("blocs", JSONArray().put(JSONObject().put("type", "TEXT").put("text", "corrigé depuis le PC")))
                .toString()
        )
        assertEquals(200, statutEcriture)

        val relue = app.repository.find(note.id)!!
        assertTrue("Rien ne doit rester en clair dans l'élément", relue.blocks.isEmpty())
        assertNotNull(relue.encrypted)
        assertFalse(
            "Le texte écrit depuis le PC doit être chiffré, comme celui tapé sur le téléphone",
            relue.encrypted!!.contains("corrigé")
        )
        assertEquals("corrigé depuis le PC", app.access.blocksOf(relue)!!.first().text)
    }

    @Test
    fun `reverrouiller sur le telephone retire aussitot la note du navigateur`() {
        val (dossier, note) = coffreVerrouille(secret = "encore secret")
        ouvrir(dossier.id, "motdepasse36")
        assertEquals(200, get("/api/note?id=${note.id}").first)

        app.access.close(dossier.id)

        assertEquals(
            "La fermeture sur le téléphone doit valoir immédiatement pour le PC",
            423,
            get("/api/note?id=${note.id}").first
        )
    }

    @Test
    fun `le pont n'expose aucun point d'entree pour les mots de passe`() {
        // Ni pour poser un verrou, ni pour l'ouvrir : le mot de passe ne doit jamais circuler.
        listOf("/api/verrouiller", "/api/deverrouiller", "/api/motdepasse", "/api/reglages").forEach {
            assertEquals("$it ne doit pas exister", 404, post(it, "{}").first)
        }
    }

    @Test
    fun `un coffre verrouille ne peut pas etre supprime depuis le PC`() {
        val (dossier, _) = coffreVerrouille(secret = "irrécupérable")
        val (statut, _) = post("/api/supprimer", """{"id":"${dossier.id}"}""")
        assertEquals(423, statut)
        assertNotNull("Le coffre doit toujours exister", app.repository.find(dossier.id))
    }

    @Test
    fun `supprimer depuis le PC laisse un avis de suppression d origine pont`() {
        val dossier = creerDossier("Brouillons")
        val note = creerNoteEnClair("Plan", parent = dossier.id)
        val (statut, _) = post("/api/supprimer", """{"id":"${dossier.id}"}""")
        assertEquals(200, statut)
        assertNull(app.repository.find(note.id))
        assertEquals(
            mapOf(dossier.id to Suppressions.ORIGINE_PONT, note.id to Suppressions.ORIGINE_PONT),
            app.repository.suppressions.tous().associate { it.id to it.origine }
        )
    }

    @Test
    fun `une suppression refusee ne laisse aucun avis`() {
        val (dossier, _) = coffreVerrouille(secret = "intouchable")
        assertEquals(423, post("/api/supprimer", """{"id":"${dossier.id}"}""").first)
        assertTrue(app.repository.suppressions.estVide())
    }

    @Test
    fun `deplacer un element protege est refuse et renvoie vers le telephone`() {
        val (dossier, _) = coffreVerrouille(secret = "peu importe")
        val destination = creerDossier("Ailleurs")
        val (statut, corps) = post(
            "/api/deplacer",
            """{"id":"${dossier.id}","parent":"${destination.id}"}"""
        )
        assertEquals(403, statut)
        assertTrue(JSONObject(corps).getString("erreur").contains("téléphone"))
    }

    @Test
    fun `le contenu d'un coffre reapparait des qu'il est ouvert sur le telephone`() {
        val (dossier, note) = coffreVerrouille(secret = "peu importe")
        assertNull(fichePeutEtreAbsente(get("/api/arbre").second, note.id))

        ouvrir(dossier.id, "motdepasse36")

        val fiche = fiche(get("/api/arbre").second, note.id)
        assertEquals("Secret", fiche.getString("titre"))
        assertFalse(fiche.getBoolean("verrouille"))
    }

    /**
     * Le cas qu'on oublie : un dossier **en clair** peut abriter un coffre fermé. Le supprimer
     * depuis le PC emporterait ce coffre avec lui — une destruction définitive décidée sur un
     * contenu que le pont n'a même pas le droit de lire.
     */
    @Test
    fun `supprimer un dossier en clair qui abrite un coffre ferme est refuse`() {
        val parent = creerDossier("Documents")
        val (coffre, _) = coffreVerrouille(secret = "irremplaçable")
        app.repository.updateItem(coffre.id) { it.copy(parentId = parent.id) }

        val (statut, corps) = post("/api/supprimer", """{"id":"${parent.id}"}""")
        assertEquals(423, statut)
        assertTrue(JSONObject(corps).getString("erreur").contains("téléphone"))
        assertNotNull("Le coffre doit avoir survécu", app.repository.find(coffre.id))
        assertNotNull(app.repository.find(parent.id))
    }

    @Test
    fun `un coffre ferme ne peut etre ni renomme ni epingle depuis le PC`() {
        val (dossier, _) = coffreVerrouille(secret = "peu importe")
        assertEquals(423, post("/api/renommer", """{"id":"${dossier.id}","titre":"Vacances"}""").first)
        assertEquals(423, post("/api/epingler", """{"id":"${dossier.id}"}""").first)
        assertEquals(423, post("/api/couleur", """{"id":"${dossier.id}","couleur":4}""").first)
        assertEquals("Coffre", app.repository.find(dossier.id)?.title)
    }

    // ------------------------------------------------------------ images et mise en forme

    /** Pose une image chiffrée sur le disque et retourne sa référence. */
    private fun poserImage(contenu: String): com.note36.app.data.ImageRef {
        val cle = ByteArray(32).also { java.security.SecureRandom().nextBytes(it) }
        val reference = com.note36.app.data.ImageRef(
            id = "img-" + contenu.hashCode(),
            key = Crypto.b64(cle),
            width = 400,
            height = 300
        )
        com.note36.app.data.ImageStore.fichier(app, reference.id)
            .writeText(Crypto.encrypt(Crypto.keyFromBytes(cle), contenu.toByteArray()))
        return reference
    }

    @Test
    fun `le navigateur recoit les octets d'une image`() {
        val reference = poserImage("OCTETS-DE-LA-PHOTO")
        val note = creerNoteEnClair("Album")
        app.access.stageBlocks(
            note.id,
            listOf(Block(id = "i", type = BlockType.IMAGE, image = reference, text = "la plage"))
        )

        val (statut, corps) = get("/api/image?note=${note.id}&bloc=i")
        assertEquals(200, statut)
        assertTrue("Les octets déchiffrés doivent arriver au navigateur", corps.contains("OCTETS-DE-LA-PHOTO"))
    }

    @Test
    fun `l'image d'un coffre ferme ne traverse pas`() {
        val reference = poserImage("PHOTO-DU-COFFRE")
        val (dossier, note) = coffreVerrouille(secret = "peu importe")
        // On remplace le contenu du coffre par une image, coffre ouvert, puis on referme.
        ouvrir(dossier.id, "motdepasse36")
        app.access.stageBlocks(note.id, listOf(Block(id = "i", type = BlockType.IMAGE, image = reference)))
        app.access.flushPendingEncrypt()
        app.access.close(dossier.id)

        val (statut, corps) = get("/api/image?note=${note.id}&bloc=i")
        assertEquals(423, statut)
        assertFalse(corps.contains("PHOTO-DU-COFFRE"))
    }

    @Test
    fun `une image demandee sur un bloc de texte est refusee`() {
        val note = creerNoteEnClair("Sans image", texte = "juste du texte")
        val blocId = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().id
        assertEquals(404, get("/api/image?note=${note.id}&bloc=$blocId").first)
    }

    /**
     * La mise en forme depuis le navigateur passe par `TextStyles`, exactement comme sur le
     * téléphone : c'est ce qui garantit qu'une couleur posée d'un côté tombe sur les mêmes
     * caractères que de l'autre.
     */
    @Test
    fun `colorer une selection depuis le PC pose la meme portion que le telephone`() {
        val note = creerNoteEnClair("Colorée", texte = "bonjour le monde")
        val blocId = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().id

        val (statut, _) = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", blocId)
                .put("debut", 0).put("fin", 7).put("couleur", 3).toString()
        )
        assertEquals(200, statut)

        val portion = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().spans.single()
        assertEquals(0, portion.start)
        assertEquals(7, portion.end)
        assertEquals(3, portion.colorIndex)
    }

    @Test
    fun `effacer le style sans selection ne vide que la portion sous le curseur`() {
        val note = creerNoteEnClair("Deux couleurs", texte = "bonjour le monde")
        val blocId = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().id
        app.repository.updateItem(note.id) { item ->
            item.copy(
                blocks = listOf(
                    Block(id = blocId, text = "bonjour le monde", spans = listOf(
                        com.note36.app.data.StyleSpan(0, 7, 3),
                        com.note36.app.data.StyleSpan(11, 16, 5)
                    ))
                )
            )
        }

        post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", blocId)
                .put("debut", 2).put("fin", 2).put("effacer", true).toString()
        )

        val restantes = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().spans
        assertEquals("Seule la portion sous le curseur devait partir", 1, restantes.size)
        assertEquals(5, restantes.single().colorIndex)
    }

    @Test
    fun `un tableau et une image ne se mettent pas en forme depuis le PC`() {
        val note = creerNoteEnClair("Mélangée")
        val reference = poserImage("photo")
        app.access.stageBlocks(
            note.id,
            listOf(
                Block(id = "t", type = BlockType.TABLE, table = com.note36.app.data.TableData()),
                Block(id = "i", type = BlockType.IMAGE, image = reference)
            )
        )
        listOf("t", "i").forEach { bloc ->
            val (statut, _) = post(
                "/api/style",
                JSONObject().put("id", note.id).put("bloc", bloc)
                    .put("debut", 0).put("fin", 1).put("couleur", 2).toString()
            )
            assertEquals("Le bloc $bloc ne doit pas être mis en forme depuis le PC", 400, statut)
        }
    }

    @Test
    fun `la mise en forme est refusee sur une note verrouillee`() {
        val (_, note) = coffreVerrouille(secret = "intact")
        val (statut, _) = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", "b")
                .put("debut", 0).put("fin", 3).put("couleur", 1).toString()
        )
        assertEquals(423, statut)
    }

    // ------------------------------------------------------------ envoi et taille d'image

    /** Le plus petit JPEG valide qui soit : 1×1 pixel. */
    private val jpeg1x1 =
        "/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRof" +
            "Hh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAAB" +
            "AAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AKp//2Q=="

    @Test
    fun `le navigateur peut ajouter une image a une note`() {
        val note = creerNoteEnClair("Album", texte = "avant")

        val (statut, corps) = post(
            "/api/image",
            JSONObject().put("id", note.id).put("donnees", jpeg1x1).put("legende", "vue de la mer").toString()
        )
        assertEquals(200, statut)
        assertTrue(JSONObject(corps).getBoolean("ok"))

        val blocs = app.access.blocksOf(app.repository.find(note.id)!!)!!
        val ajoute = blocs.last()
        assertEquals(BlockType.IMAGE, ajoute.type)
        assertEquals("vue de la mer", ajoute.text)
        assertNotNull("Le bloc doit porter une référence d'image", ajoute.image)

        // Le fichier existe réellement, et la note en tient la liste hors du contenu chiffré.
        assertNotNull(com.note36.app.data.ImageStore.lireChiffre(app, ajoute.image!!.id))
        assertTrue(app.repository.find(note.id)!!.imageIds.contains(ajoute.image!!.id))
    }

    @Test
    fun `un envoi qui n'est pas une image est refuse`() {
        val note = creerNoteEnClair("Album")
        val (statut, _) = post(
            "/api/image",
            JSONObject().put("id", note.id)
                .put("donnees", android.util.Base64.encodeToString("pas une image".toByteArray(), android.util.Base64.DEFAULT))
                .toString()
        )
        assertEquals(
            "Ce qui arrive du réseau n'est pas une image tant qu'on ne l'a pas décodée",
            400,
            statut
        )
    }

    @Test
    fun `en lecture seule, aucune image ne peut etre envoyee`() {
        val note = creerNoteEnClair("Album")
        app.settings.setWebEdit(false)
        try {
            assertEquals(
                403,
                post("/api/image", JSONObject().put("id", note.id).put("donnees", jpeg1x1).toString()).first
            )
        } finally {
            app.settings.setWebEdit(true)
        }
        assertTrue(app.repository.find(note.id)!!.imageIds.isEmpty())
    }

    @Test
    fun `on ne verse pas d'image dans un coffre ferme`() {
        val (_, note) = coffreVerrouille(secret = "intact")
        val (statut, _) = post(
            "/api/image",
            JSONObject().put("id", note.id).put("donnees", jpeg1x1).toString()
        )
        assertEquals(423, statut)
    }

    @Test
    fun `la largeur d'affichage se regle depuis le PC et reste dans ses bornes`() {
        val note = creerNoteEnClair("Album")
        post("/api/image", JSONObject().put("id", note.id).put("donnees", jpeg1x1).toString())
        val blocId = app.access.blocksOf(app.repository.find(note.id)!!)!!.last().id

        // 1.22 : le PC règle SA largeur, en pixels CSS ; celle du téléphone n'est pas touchée.
        val (statut, _) = post(
            "/api/image-taille",
            JSONObject().put("id", note.id).put("bloc", blocId).put("largeurPc", 320).toString()
        )
        assertEquals(200, statut)
        val image = app.access.blocksOf(app.repository.find(note.id)!!)!!.last().image!!
        assertEquals(320, image.largeurPc)
        assertEquals(0f, image.largeurTelephone, 0.001f)

        // Une valeur aberrante venue du réseau est ramenée dans les bornes, pas refusée :
        // l'affichage doit rester sain sans faire échouer la requête.
        post(
            "/api/image-taille",
            JSONObject().put("id", note.id).put("bloc", blocId).put("largeurPc", 9_999_999).toString()
        )
        assertEquals(4000, app.access.blocksOf(app.repository.find(note.id)!!)!!.last().image!!.largeurPc)

        // 0 : retour à l'automatique (l'image entière).
        post("/api/image-taille", JSONObject().put("id", note.id).put("bloc", blocId).put("largeurPc", 0).toString())
        assertEquals(0, app.access.blocksOf(app.repository.find(note.id)!!)!!.last().image!!.largeurPc)
    }

    @Test
    fun `redimensionner un bloc qui n'est pas une image est refuse`() {
        val note = creerNoteEnClair("Texte", texte = "bonjour")
        val blocId = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().id
        val (statut, _) = post(
            "/api/image-taille",
            JSONObject().put("id", note.id).put("bloc", blocId).put("largeurPc", 300).toString()
        )
        assertEquals(400, statut)
    }

    // ------------------------------------------------------------ tableaux

    private fun noteAvecTableau(): Pair<Item, String> {
        val note = creerNoteEnClair("Tableau")
        val bloc = Block(
            type = BlockType.TABLE,
            table = TableData(
                rows = listOf(listOf("A", "B"), listOf("1", "2"), listOf("3", "4")),
                cellSpans = mapOf("2:1" to listOf(StyleSpan(0, 1, colorIndex = 2)))
            )
        )
        app.repository.updateItem(note.id) { it.copy(blocks = listOf(bloc)) }
        return note to bloc.id
    }

    private fun tableauDe(note: Item): TableData =
        app.access.blocksOf(app.repository.find(note.id)!!)!!.first().table!!

    @Test
    fun `colorer plusieurs cellules entieres depuis le PC`() {
        val (note, bloc) = noteAvecTableau()
        val cellules = JSONArray()
            .put(JSONObject().put("ligne", 1).put("colonne", 0))
            .put(JSONObject().put("ligne", 2).put("colonne", 0))
        val (statut, corps) = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", bloc).put("cellules", cellules)
                .put("entiere", true).put("couleur", 5).toString()
        )
        assertEquals(200, statut)
        assertEquals(app.repository.find(note.id)!!.updatedAt, JSONObject(corps).getLong("modifie"))
        val table = tableauDe(note)
        assertEquals(listOf(StyleSpan(0, 1, colorIndex = 5)), table.spansAt(1, 0))
        assertEquals(listOf(StyleSpan(0, 1, colorIndex = 5)), table.spansAt(2, 0))
        // La couleur déjà posée ailleurs n'est pas touchée.
        assertEquals(2, table.spansAt(2, 1).first().colorIndex)
    }

    @Test
    fun `gras depuis le PC sur un paragraphe, puis retire`() {
        val note = creerNoteEnClair("Gras", texte = "bonjour le monde")
        val bloc = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().id
        fun basculer(attribut: String) = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", bloc).put("debut", 0).put("fin", 7).put("basculer", attribut).toString()
        ).first
        assertEquals(200, basculer("gras"))
        assertEquals(200, basculer("italique"))
        assertEquals(listOf(StyleSpan(0, 7, bold = true, italic = true)),
            app.access.blocksOf(app.repository.find(note.id)!!)!!.first().spans)
        assertEquals(200, basculer("gras"))
        assertEquals(listOf(StyleSpan(0, 7, italic = true)),
            app.access.blocksOf(app.repository.find(note.id)!!)!!.first().spans)
    }

    @Test
    fun `gras sur plusieurs cellules dont une deja en gras les met toutes en gras`() {
        val note = creerNoteEnClair("Cellules")
        val bloc = Block(
            type = BlockType.TABLE,
            table = TableData(
                rows = listOf(listOf("Nom", "Âge"), listOf("Alice", "30")),
                cellSpans = mapOf("1:0" to listOf(StyleSpan(0, 5, bold = true)))
            )
        )
        app.repository.updateItem(note.id) { it.copy(blocks = listOf(bloc)) }
        val cellules = JSONArray()
            .put(JSONObject().put("ligne", 1).put("colonne", 0))
            .put(JSONObject().put("ligne", 1).put("colonne", 1))
        fun basculer() = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", bloc.id).put("cellules", cellules)
                .put("entiere", true).put("basculer", "gras").toString()
        ).first
        // Pas de damier : la cellule déjà en gras le reste, l'autre le devient.
        assertEquals(200, basculer())
        assertEquals(listOf(StyleSpan(0, 5, bold = true)), tableauDe(note).spansAt(1, 0))
        assertEquals(listOf(StyleSpan(0, 2, bold = true)), tableauDe(note).spansAt(1, 1))
        // Toutes en gras : un second appui retire le gras partout.
        assertEquals(200, basculer())
        assertTrue(tableauDe(note).spansAt(1, 0).isEmpty())
        assertTrue(tableauDe(note).spansAt(1, 1).isEmpty())
    }

    @Test
    fun `surligneur, exposant et taille en points depuis le PC sur des cellules`() {
        val (note, bloc) = noteAvecTableau()
        val cellules = JSONArray().put(JSONObject().put("ligne", 1).put("colonne", 0))
        fun envoyer(corps: JSONObject) = post(
            "/api/style",
            corps.put("id", note.id).put("bloc", bloc).put("cellules", cellules).put("entiere", true).toString()
        ).first
        assertEquals(200, envoyer(JSONObject().put("surligneur", 24)))
        assertEquals(200, envoyer(JSONObject().put("basculer", "exposant")))
        assertEquals(200, envoyer(JSONObject().put("taillePt", 18)))
        assertEquals(listOf(StyleSpan(0, 1, highlight = 24, position = 1, taillePt = 18)), tableauDe(note).spansAt(1, 0))
        assertEquals(200, envoyer(JSONObject().put("retirerSurligneur", true)))
        assertEquals(listOf(StyleSpan(0, 1, position = 1, taillePt = 18)), tableauDe(note).spansAt(1, 0))
    }

    @Test
    fun `colorer seulement une portion du texte d'une cellule`() {
        val note = creerNoteEnClair("Portion")
        val bloc = Block(type = BlockType.TABLE, table = TableData(rows = listOf(listOf("Claire Duchamps", "x"))))
        app.repository.updateItem(note.id) { it.copy(blocks = listOf(bloc)) }
        val (statut, _) = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", bloc.id)
                .put("cellules", JSONArray().put(JSONObject().put("ligne", 0).put("colonne", 0)))
                .put("debut", 7).put("fin", 15).put("couleur", 14).toString()
        )
        assertEquals(200, statut)
        assertEquals(listOf(StyleSpan(7, 15, colorIndex = 14)), tableauDe(note).spansAt(0, 0))
    }

    @Test
    fun `une cellule hors du tableau est refusee`() {
        val (note, bloc) = noteAvecTableau()
        val (statut, _) = post(
            "/api/style",
            JSONObject().put("id", note.id).put("bloc", bloc)
                .put("cellules", JSONArray().put(JSONObject().put("ligne", 9).put("colonne", 0)))
                .put("couleur", 1).toString()
        )
        assertEquals(400, statut)
    }

    @Test
    fun `coller un tableau plus grand agrandit le tableau et garde la forme d'origine`() {
        val (note, bloc) = noteAvecTableau()   // 3 lignes × 2 colonnes, couleur en 2:1
        fun c(texte: String, couleur: Int? = null) =
            JSONObject().put("texte", texte).put("couleur", couleur ?: JSONObject.NULL)
        val grille = JSONArray()
            .put(JSONArray().put(c("Nom")).put(c("Début")).put(c("Fin")))
            .put(JSONArray().put(c("Alice", 14)).put(c("2018")).put(c("2024")))
            .put(JSONArray().put(c("Bob")).put(c("2019")).put(c("")))
            .put(JSONArray().put(c("Chloé")).put(c("2020")).put(c("2021", 18)))
        val (statut, corps) = post(
            "/api/coller",
            JSONObject().put("id", note.id).put("bloc", bloc).put("ligne", 1).put("colonne", 0)
                .put("cellules", grille).toString()
        )
        assertEquals(200, statut)
        assertEquals(app.repository.find(note.id)!!.updatedAt, JSONObject(corps).getLong("modifie"))
        val table = tableauDe(note)
        assertEquals(5, table.rowCount)
        assertEquals(3, table.colCount)
        assertEquals(listOf("A", "B", ""), table.rows[0])          // la ligne au-dessus est intacte
        assertEquals(listOf("Nom", "Début", "Fin"), table.rows[1])
        assertEquals(listOf("Chloé", "2020", "2021"), table.rows[4])
        assertEquals(listOf(StyleSpan(0, 5, colorIndex = 14)), table.spansAt(2, 0))
        assertEquals(listOf(StyleSpan(0, 4, colorIndex = 18)), table.spansAt(4, 2))
        // L'ancienne couleur en 2:1 est remplacée par le format d'origine : aucune.
        assertTrue(table.spansAt(2, 1).isEmpty())
    }

    /** D-043 (FR-114) : largeur = la plus longue ligne, pas la première ; même cas que le PC. */
    @Test
    fun `coller dans un tableau irregulier ne perd aucune cellule`() {
        /** Colle `texte` en (ligne, colonne) d'une note neuve au tableau [[a],[b,c,d]]. */
        fun collerDansIrregulier(ligne: Int, colonne: Int, texte: String): Pair<Int, Item> {
            val note = creerNoteEnClair("Irrégulier")
            val bloc = Block(
                type = BlockType.TABLE,
                table = TableData(rows = listOf(listOf("a"), listOf("b", "c", "d")), headerRow = false)
            )
            app.repository.updateItem(note.id) { it.copy(blocks = listOf(bloc)) }
            val cellules = JSONArray().put(JSONArray().put(JSONObject().put("texte", texte)))
            val (statut, _) = post(
                "/api/coller",
                JSONObject().put("id", note.id).put("bloc", bloc.id).put("ligne", ligne).put("colonne", colonne)
                    .put("cellules", cellules).toString()
            )
            return statut to note
        }
        val (statut, note) = collerDansIrregulier(0, 0, "x")
        assertEquals(200, statut)
        assertEquals(listOf(listOf("x", "", ""), listOf("b", "c", "d")), tableauDe(note).rows)
        // Une cellule hors de la première ligne mais dans la plus longue n'est pas refusée.
        val (statutLoin, autre) = collerDansIrregulier(1, 2, "y")
        assertEquals(200, statutLoin)
        assertEquals(listOf(listOf("a", "", ""), listOf("b", "c", "y")), tableauDe(autre).rows)
    }

    @Test
    fun `un collage qui depasserait la largeur maximale est refuse`() {
        val (note, bloc) = noteAvecTableau()
        val ligne = JSONArray()
        repeat(150) { ligne.put(JSONObject().put("texte", "x")) }
        val (statut, _) = post(
            "/api/coller",
            JSONObject().put("id", note.id).put("bloc", bloc).put("ligne", 0).put("colonne", 0)
                .put("cellules", JSONArray().put(ligne)).toString()
        )
        assertEquals(413, statut)
        assertEquals(2, tableauDe(note).colCount)
    }

    @Test
    fun `inserer une ligne et une colonne entre deux existantes depuis le PC`() {
        val (note, bloc) = noteAvecTableau()
        val (statut, corps) = post(
            "/api/tableau",
            JSONObject().put("id", note.id).put("bloc", bloc).put("operation", "insererLigne").put("index", 2).toString()
        )
        assertEquals(200, statut)
        // La date renvoyée évite le 409 au prochain enregistrement de la page.
        assertEquals(app.repository.find(note.id)!!.updatedAt, JSONObject(corps).getLong("modifie"))
        assertEquals(listOf("A", "1", "", "3"), tableauDe(note).rows.map { it[0] })
        assertEquals(2, tableauDe(note).spansAt(3, 1).first().colorIndex)

        post(
            "/api/tableau",
            JSONObject().put("id", note.id).put("bloc", bloc).put("operation", "insererColonne").put("index", 1).toString()
        )
        assertEquals(listOf("A", "", "B"), tableauDe(note).rows[0])
    }

    @Test
    fun `le tableau refuse ce qui sort de ses bornes`() {
        val (note, bloc) = noteAvecTableau()
        fun op(operation: String, index: Int) = post(
            "/api/tableau",
            JSONObject().put("id", note.id).put("bloc", bloc).put("operation", operation).put("index", index).toString()
        ).first
        assertEquals(400, op("insererLigne", 0))   // au-dessus de la ligne de titres
        assertEquals(400, op("insererLigne", 99))
        assertEquals(400, op("supprimerColonne", 5))
        assertEquals(400, op("inconnue", 0))
        assertEquals(200, op("supprimerLigne", 1))
        assertEquals(2, tableauDe(note).rowCount)
    }

    // ------------------------------------------------------------ garde-fous d'écriture

    @Test
    fun `en lecture seule, toute ecriture est refusee`() {
        val note = creerNoteEnClair("Intacte", texte = "original")
        app.settings.setWebEdit(false)
        try {
            assertEquals(403, post("/api/renommer", """{"id":"${note.id}","titre":"changé"}""").first)
            assertEquals(403, post("/api/supprimer", """{"id":"${note.id}"}""").first)
            assertEquals(
                403,
                post(
                    "/api/note",
                    JSONObject().put("id", note.id)
                        .put("blocs", JSONArray().put(JSONObject().put("type", "TEXT").put("text", "x")))
                        .toString()
                ).first
            )
            // La lecture, elle, reste ouverte : c'est tout l'intérêt du réglage.
            assertEquals(200, get("/api/note?id=${note.id}").first)
            assertEquals("original", app.access.blocksOf(app.repository.find(note.id)!!)!!.first().text)
        } finally {
            app.settings.setWebEdit(true)
        }
    }

    @Test
    fun `une note modifiee sur le telephone n'est pas ecrasee en silence`() {
        val note = creerNoteEnClair("Partagée", texte = "version PC")
        val base = app.repository.find(note.id)!!.updatedAt

        // Le téléphone écrit pendant que l'onglet est resté ouvert.
        Thread.sleep(5)
        app.repository.updateItem(note.id) {
            it.copy(blocks = listOf(Block(type = BlockType.TEXT, text = "version téléphone")))
        }

        val (statut, corps) = post(
            "/api/note",
            JSONObject().put("id", note.id).put("base", base)
                .put("blocs", JSONArray().put(JSONObject().put("type", "TEXT").put("text", "version PC modifiée")))
                .toString()
        )
        assertEquals(409, statut)
        assertTrue(JSONObject(corps).getString("erreur").contains("téléphone"))
        assertEquals(
            "version téléphone",
            app.access.blocksOf(app.repository.find(note.id)!!)!!.first().text
        )
    }

    @Test
    fun `une note demesuree est refusee plutot que d'engloutir le telephone`() {
        val note = creerNoteEnClair("Grande")
        val blocs = JSONArray()
        repeat(2_100) { blocs.put(JSONObject().put("type", "TEXT").put("text", "x")) }
        val (statut, _) = post("/api/note", JSONObject().put("id", note.id).put("blocs", blocs).toString())
        assertEquals(413, statut)
    }

    @Test
    fun `un titre venu du reseau ne peut pas couper une reponse en deux`() {
        val note = creerNoteEnClair("Sage")
        post("/api/renommer", JSONObject().put("id", note.id).put("titre", "mal\r\nContent-Length: 0").toString())
        val titre = app.repository.find(note.id)!!.title
        assertFalse("Un saut de ligne dans un titre couperait la réponse HTTP", titre.contains("\r"))
        assertFalse(titre.contains("\n"))
    }

    @Test
    fun `la mise en forme posee sur le telephone survit a une correction faite depuis le PC`() {
        val note = creerNoteEnClair("Colorée")
        val bloc = Block(
            id = "b1",
            type = BlockType.TEXT,
            text = "bonjour",
            spans = listOf(com.note36.app.data.StyleSpan(start = 0, end = 7, colorIndex = 3))
        )
        app.repository.updateItem(note.id) { it.copy(blocks = listOf(bloc)) }

        // Le PC insère un mot au début et renvoie les portions telles qu'il les a reçues.
        val envoi = JSONArray().put(
            JSONObject()
                .put("id", "b1")
                .put("type", "TEXT")
                .put("text", "eh bonjour")
                .put("spans", JSONArray().put(JSONObject().put("start", 0).put("end", 7).put("colorIndex", 3)))
        )
        assertEquals(200, post("/api/note", JSONObject().put("id", note.id).put("blocs", envoi).toString()).first)

        val relu = app.access.blocksOf(app.repository.find(note.id)!!)!!.first()
        assertEquals("eh bonjour", relu.text)
        val portion = relu.spans.first()
        assertEquals("La couleur doit suivre le mot, pas rester sur les positions d'origine", 3, portion.colorIndex)
        assertEquals(10, portion.end)
    }

    // ------------------------------------------------------------ le serveur lui-même

    /**
     * Le bogue des quarante-cinq secondes, dans 36Messages : un navigateur *préconnecte*, c'est-à-dire
     * qu'il ouvre des prises à l'avance sans rien y envoyer. Avec un vivier dont le cœur était plus
     * petit que le maximum, ces prises muettes occupaient tous les fils disponibles et la requête
     * utile attendait derrière. Vu de l'utilisateur : « il ne se passe rien ».
     */
    @Test
    fun `des connexions muettes ne bloquent pas la requete suivante`() {
        val muettes = (1..6).map { Socket("127.0.0.1", port) }
        try {
            val debut = System.currentTimeMillis()
            val (statut, _) = get("/api/arbre")
            val duree = System.currentTimeMillis() - debut
            assertEquals(200, statut)
            assertTrue(
                "Servie en $duree ms alors que six prises muettes étaient ouvertes : le vivier " +
                    "de fils est de nouveau mal réglé",
                duree < 3_000
            )
        } finally {
            muettes.forEach { runCatching { it.close() } }
        }
    }

    @Test
    fun `les reponses portent la politique de securite et interdisent la mise en cache`() {
        val connexion = URL("http://127.0.0.1:$port/api/arbre").openConnection() as HttpURLConnection
        connexion.setRequestProperty("X-36-Jeton", jeton)
        connexion.inputStream.use { it.readBytes() }
        assertEquals("no-store", connexion.getHeaderField("Cache-Control"))
        assertEquals("nosniff", connexion.getHeaderField("X-Content-Type-Options"))
        val csp = connexion.getHeaderField("Content-Security-Policy").orEmpty()
        assertTrue("La page ne doit rien pouvoir envoyer ailleurs", csp.contains("connect-src 'self'"))
        assertTrue(csp.contains("default-src 'none'"))
        connexion.disconnect()
    }

    @Test
    fun `une requete illisible ne fait pas tomber le serveur`() {
        Socket("127.0.0.1", port).use { prise ->
            prise.getOutputStream().write("n'importe quoi\r\n\r\n".toByteArray())
            prise.getOutputStream().flush()
        }
        assertEquals("Le serveur doit continuer à servir", 200, get("/api/arbre").first)
    }

    // ------------------------------------------------------------ adresses (objectif Bluetooth / USB)

    /**
     * Le nom des interfaces est ce qui permet d'annoncer « Bluetooth » ou « Câble USB » plutôt
     * qu'une adresse nue. C'est toute la différence entre un pont joignable depuis un PC qui
     * n'est pas sur le même Wi-Fi et un pont dont personne ne sait quoi taper.
     */
    @Test
    fun `les liaisons point a point sont nommees et passent devant le Wi-Fi`() {
        assertEquals("Bluetooth", WebBridge.libelle("bnep0"))
        assertEquals("Câble USB", WebBridge.libelle("rndis0"))
        assertEquals("Câble USB", WebBridge.libelle("usb0"))
        assertEquals("Wi-Fi", WebBridge.libelle("wlan0"))
        assertEquals("Données mobiles", WebBridge.libelle("rmnet_data0"))
        // Un nom inconnu vaut mieux qu'une adresse sans étiquette.
        assertEquals("truc9", WebBridge.libelle("truc9"))

        assertTrue(
            "Le câble et le Bluetooth ne traversent aucun réseau partagé : ils doivent être proposés d'abord",
            WebBridge.rang("Câble USB") < WebBridge.rang("Wi-Fi")
        )
        assertTrue(WebBridge.rang("Bluetooth") < WebBridge.rang("Wi-Fi"))
        assertTrue(WebBridge.rang("Wi-Fi") < WebBridge.rang("Données mobiles"))
    }

    @Test
    fun `le pont n'utilise pas le port de 36Messages`() {
        assertEquals(8037, PORT)
    }

    // ------------------------------------------------------------ utilitaires

    // ------------------------------------------------------------ API d'automatisation (FR-087)

    private fun chercher(texte: String, limite: Int? = null): Pair<Int, String> = get(
        "/api/rechercher?texte=" + java.net.URLEncoder.encode(texte, "UTF-8") +
            (limite?.let { "&limite=$it" } ?: "")
    )

    private fun resultats(corps: String): List<JSONObject> {
        val liste = JSONObject(corps).getJSONArray("resultats")
        return (0 until liste.length()).map { liste.getJSONObject(it) }
    }

    @Test
    fun `la recherche suit les regles de visibilite de l'arbre`() {
        val note = creerNoteEnClair("Recette", texte = "Une PÂTE brisée maison, puis la pate encore")
        val titre = creerNoteEnClair("Pâtes fraîches", texte = "rien d'autre")
        val (dossier, cachee) = coffreVerrouille(secret = "la pâte secrète de grand-mère")

        val (statut, corps) = chercher("pâte")
        assertEquals(200, statut)
        val trouves = resultats(corps)
        // Le titre d'abord, puis le contenu ; sans majuscules ni accents.
        assertEquals(listOf(titre.id, note.id), trouves.map { it.getString("id") })
        assertTrue(trouves[0].getBoolean("dansTitre"))
        assertEquals(2, trouves[1].getInt("occurrences"))
        assertTrue(trouves[1].getString("extrait").contains("PÂTE"))
        assertFalse("Rien d'un coffre fermé, pas même le titre", corps.contains("secrète") || corps.contains(cachee.id))

        // Coffre ouvert sur le téléphone : la note est listée, mais cherchée par son titre seul
        // (FR-114) ; son contenu n'est ni cherché ni cité.
        ouvrir(dossier.id, "motdepasse36")
        val (_, parContenu) = chercher("grand-mère")
        assertTrue(resultats(parContenu).none { it.getString("id") == cachee.id })
        assertFalse(parContenu.contains("secrète"))
    }

    @Test
    fun `la recherche ne cite jamais le contenu d'un element protege, meme ouvert`() {
        // Note d'un coffre ouvert : trouvée par son titre, sans occurrence ni extrait.
        val (dossier, cachee) = coffreVerrouille(secret = "Secret de la pâte feuilletée")
        ouvrir(dossier.id, "motdepasse36")
        val (statut, corps) = chercher("secret")
        assertEquals(200, statut)
        val trouvee = resultats(corps).single { it.getString("id") == cachee.id }
        assertTrue(trouvee.getBoolean("dansTitre"))
        assertEquals(0, trouvee.getInt("occurrences"))
        assertTrue(trouvee.isNull("extrait"))
        assertFalse("Aucun extrait du coffre ouvert", corps.contains("feuilletée"))

        // Note porteuse de son propre verrou, ouverte : même règle.
        val (info, cle) = Crypto.createLock("motdepasse36")
        val porteuse = creerNoteEnClair("Carnet chiffré")
        app.repository.updateItem(porteuse.id) {
            it.copy(
                lock = info,
                lockOwnerId = porteuse.id,
                blocks = emptyList(),
                encrypted = app.access.encodeBlocks(cle, listOf(Block(type = BlockType.TEXT, text = "code du portail 4512"))),
            )
        }
        ouvrir(porteuse.id, "motdepasse36")
        assertNotNull(app.access.blocksOf(app.repository.find(porteuse.id)!!))
        assertTrue(resultats(chercher("portail").second).none { it.getString("id") == porteuse.id })
        val parTitre = chercher("carnet").second
        val fiche = resultats(parTitre).single { it.getString("id") == porteuse.id }
        assertTrue(fiche.isNull("extrait"))
        assertFalse(parTitre.contains("4512"))

        // Note en clair rangée sous un dossier protégé (sans lockOwnerId) : le parent suffit.
        val enClair = creerNoteEnClair("Liste", parent = dossier.id, texte = "farine et beurre doux")
        assertTrue(resultats(chercher("beurre").second).none { it.getString("id") == enClair.id })
        // Témoin : la même note hors du coffre est cherchée dans son contenu, avec extrait.
        val temoin = creerNoteEnClair("Témoin", texte = "farine et beurre doux")
        val trouveTemoin = resultats(chercher("beurre").second).single()
        assertEquals(temoin.id, trouveTemoin.getString("id"))
        assertTrue(trouveTemoin.getString("extrait").contains("beurre"))
    }

    @Test
    fun `la recherche borne l'extrait, la limite et refuse le vide`() {
        val long = "a".repeat(500) + " aiguille " + "b".repeat(500)
        repeat(3) { creerNoteEnClair("Botte $it", texte = long) }
        val trouves = resultats(chercher("aiguille", limite = 2).second)
        assertEquals(2, trouves.size)
        val extrait = trouves[0].getString("extrait")
        assertTrue("Extrait de ${extrait.length} caractères", extrait.length <= 160)
        assertTrue(extrait.contains("aiguille") && extrait.startsWith("…") && extrait.endsWith("…"))
        assertEquals(3, JSONObject(chercher("aiguille", limite = 2).second).getInt("total"))
        assertEquals(400, chercher("   ").first)
        assertEquals(405, post("/api/rechercher", "{}").first)
    }

    @Test
    fun `epingler avec valeur est idempotent, sans valeur bascule comme avant`() {
        val note = creerNoteEnClair("Épingle")
        val (statut, corps) = post("/api/epingler", """{"id":"${note.id}","valeur":true}""")
        assertEquals(200, statut)
        assertTrue(JSONObject(corps).getBoolean("epingle"))
        val apres = app.repository.find(note.id)!!
        assertTrue(apres.pinned)
        // Même valeur : rien n'est écrit, la date ne bouge pas.
        Thread.sleep(5)
        assertEquals(200, post("/api/epingler", """{"id":"${note.id}","valeur":true}""").first)
        assertEquals(apres.updatedAt, app.repository.find(note.id)!!.updatedAt)
        // Sans valeur : bascule (rétrocompatible).
        assertFalse(JSONObject(post("/api/epingler", """{"id":"${note.id}"}""").second).getBoolean("epingle"))
        assertFalse(app.repository.find(note.id)!!.pinned)
        assertEquals(400, post("/api/epingler", """{"id":"${note.id}","valeur":"oui"}""").first)
    }

    private fun blocsJson(vararg textes: String): JSONArray {
        val tableau = JSONArray()
        textes.forEach { tableau.put(JSONObject().put("type", "TEXT").put("text", it)) }
        return tableau
    }

    @Test
    fun `ajouter des blocs a la fin ou au debut sans renvoyer la note`() {
        val note = creerNoteEnClair("Journal", texte = "milieu")
        val idMilieu = note.blocks.first().id
        fun ajouter(position: String?, blocs: JSONArray) = post(
            "/api/ajouter",
            JSONObject().put("id", note.id).put("blocs", blocs)
                .apply { if (position != null) put("position", position) }.toString()
        )
        assertEquals(200, ajouter(null, blocsJson("fin")).first)
        val (statut, corps) = ajouter("debut", blocsJson("début"))
        assertEquals(200, statut)
        assertEquals(1, JSONObject(corps).getInt("ajoutes"))
        val blocs = app.access.blocksOf(app.repository.find(note.id)!!)!!
        assertEquals(listOf("début", "milieu", "fin"), blocs.map { it.text })
        // Un identifiant déjà pris est remplacé.
        ajouter("fin", JSONArray().put(JSONObject().put("id", idMilieu).put("text", "copie")))
        val ids = app.access.blocksOf(app.repository.find(note.id)!!)!!.map { it.id }
        assertEquals(ids.size, ids.distinct().size)

        assertEquals(400, ajouter("ailleurs", blocsJson("x")).first)
        assertEquals(400, ajouter("fin", JSONArray()).first)
        assertEquals(413, ajouter("fin", blocsJson(*Array(2_001) { "b" })).first)
    }

    @Test
    fun `ajouter dans un coffre exige qu'il soit ouvert, et reste chiffre`() {
        val (dossier, note) = coffreVerrouille(secret = "début secret")
        val corps = JSONObject().put("id", note.id).put("blocs", blocsJson("ajout du PC")).toString()
        assertEquals(423, post("/api/ajouter", corps).first)
        ouvrir(dossier.id, "motdepasse36")
        assertEquals(200, post("/api/ajouter", corps).first)
        val relue = app.repository.find(note.id)!!
        assertTrue(relue.blocks.isEmpty())
        assertFalse(relue.encrypted!!.contains("ajout"))
        assertEquals(listOf("début secret", "ajout du PC"), app.access.blocksOf(relue)!!.map { it.text })
    }

    @Test
    fun `remplacer recale les portions et n'ecrit rien sans changement`() {
        val note = creerNoteEnClair("Lettre", texte = "Bonjour le monde")
        app.repository.updateItem(note.id) {
            it.copy(blocks = listOf(it.blocks.first().copy(spans = listOf(StyleSpan(11, 16, bold = true)))))
        }
        val (statut, corps) = post(
            "/api/remplacer",
            """{"id":"${note.id}","chercher":"BONJOUR","remplacer":"Salut"}"""
        )
        assertEquals(200, statut)
        assertEquals(1, JSONObject(corps).getInt("remplacements"))
        val bloc = app.access.blocksOf(app.repository.find(note.id)!!)!!.first()
        assertEquals("Salut le monde", bloc.text)
        assertEquals(listOf(StyleSpan(9, 14, bold = true)), bloc.spans)

        val avant = app.repository.find(note.id)!!.updatedAt
        Thread.sleep(5)
        val rien = post("/api/remplacer", """{"id":"${note.id}","chercher":"absent","remplacer":"x"}""")
        assertEquals(0, JSONObject(rien.second).getInt("remplacements"))
        post("/api/remplacer", """{"id":"${note.id}","chercher":"monde","remplacer":"monde"}""")
        assertEquals(avant, app.repository.find(note.id)!!.updatedAt)

        val trois = creerNoteEnClair("Trois", texte = "a a a")
        post("/api/remplacer", """{"id":"${trois.id}","chercher":"a","remplacer":"b","tout":false}""")
        assertEquals("b a a", app.access.blocksOf(app.repository.find(trois.id)!!)!!.first().text)
        post("/api/remplacer", """{"id":"${trois.id}","chercher":"A","remplacer":"c"}""")
        assertEquals("b c c", app.access.blocksOf(app.repository.find(trois.id)!!)!!.first().text)
        assertEquals(400, post("/api/remplacer", """{"id":"${trois.id}","chercher":"","remplacer":"c"}""").first)
        assertEquals(400, post("/api/remplacer", """{"id":"${trois.id}","chercher":"b"}""").first)
    }

    @Test
    fun `creer accepte des blocs initiaux, chiffres dans un coffre ouvert`() {
        val (statut, corps) = post(
            "/api/creer",
            JSONObject().put("type", "note").put("titre", "Prête").put("blocs", blocsJson("un", "deux")).toString()
        )
        assertEquals(200, statut)
        val cree = app.repository.find(JSONObject(corps).getString("id"))!!
        assertEquals(listOf("un", "deux"), cree.blocks.map { it.text })

        val (dossier, _) = coffreVerrouille(secret = "x")
        ouvrir(dossier.id, "motdepasse36")
        val dans = post(
            "/api/creer",
            JSONObject().put("titre", "Dedans").put("parent", dossier.id).put("blocs", blocsJson("caché")).toString()
        )
        val chiffree = app.repository.find(JSONObject(dans.second).getString("id"))!!
        assertTrue(chiffree.blocks.isEmpty())
        assertEquals(listOf("caché"), app.access.blocksOf(chiffree)!!.map { it.text })

        assertEquals(
            400,
            post("/api/creer", JSONObject().put("type", "dossier").put("blocs", blocsJson("x")).toString()).first
        )
        assertEquals(
            413,
            post("/api/creer", JSONObject().put("titre", "Trop").put("blocs", blocsJson(*Array(2_001) { "b" })).toString()).first
        )
    }

    @Test
    fun `l'etat donne le nom de l'appareil`() {
        val etat = JSONObject(get("/api/etat").second)
        assertTrue(etat.getString("nomAppareil").isNotBlank())
    }

    // ------------------------------------------------------------ deux écrans, coupures, téléphone plein

    private fun enregistrer(note: Item, base: Long, texte: String, page: String? = null, revision: Int? = null): Pair<Int, String> = post(
        "/api/note",
        JSONObject().put("id", note.id).put("base", base).put("titre", note.title).put("portionsAJour", true)
            .put("blocs", JSONArray().put(JSONObject().put("id", note.blocks.first().id).put("type", "TEXT").put("text", texte)))
            .apply { if (page != null) put("page", page) }
            .apply { if (revision != null) put("revision", revision) }.toString()
    )

    private fun texteDe(note: Item): String = app.access.blocksOf(app.repository.find(note.id)!!)!!.first().text

    /**
     * La synchronisation peut poser une version **plus ancienne** que celle que la page a lue
     * (conflit tranché pour le PC, horloge en retard) : c'est quand même une autre version.
     */
    @Test
    fun `une version plus ancienne posee entre-temps n'est pas ecrasee non plus`() {
        val note = creerNoteEnClair("Journal", texte = "lue par la page")
        app.repository.update { liste ->
            liste.map {
                if (it.id == note.id) it.copy(updatedAt = note.updatedAt - 600_000, blocks = listOf(note.blocks.first().copy(text = "choisie"))) else it
            }
        }
        assertEquals(409, enregistrer(note, note.updatedAt, "ancienne page").first)
        assertEquals("choisie", texteDe(note))
    }

    @Test
    fun `redimensionner une image dit la version trouvee, pour que la page sache ce qu'elle ignore`() {
        val note = creerNoteEnClair("Photo", texte = "légende")
        val image = Block(type = BlockType.IMAGE, image = poserImage("octets"))
        app.repository.updateItem(note.id) { it.copy(blocks = it.blocks + image) }
        val lue = app.repository.find(note.id)!!.updatedAt
        Thread.sleep(5)
        app.repository.updateItem(note.id) { it.copy(blocks = it.blocks + Block(text = "ajouté sur le téléphone")) }
        val surLeTelephone = app.repository.find(note.id)!!.updatedAt

        val (statut, corps) = post("/api/image-taille", JSONObject().put("id", note.id).put("bloc", image.id).put("largeurPc", 200).toString())
        assertEquals(200, statut)
        val avant = JSONObject(corps).optLong("avant")
        assertEquals("La réponse doit dire quelle version a été modifiée", surLeTelephone, avant)
        assertTrue(avant != lue)
    }

    /** Un téléphone plein : un dossier occupé tient la place du fichier de notes. */
    private fun remplir(): () -> Unit {
        val fichier = java.io.File(app.filesDir, "36note.json")
        fichier.delete()
        fichier.mkdirs()
        java.io.File(fichier, "occupe").writeText("x")
        return { fichier.deleteRecursively() }
    }

    @Test
    fun `telephone plein, une ecriture ne se dit pas enregistree`() {
        val note = creerNoteEnClair("Journal", texte = "avant")
        val liberer = remplir()
        try {
            val (statut, corps) = enregistrer(note, note.updatedAt, "trop")
            assertEquals(corps, 507, statut)
            // La date suit quand même : la page réessaie sans se faire refuser sa propre écriture.
            val modifie = JSONObject(corps).getLong("modifie")
            assertEquals(app.repository.find(note.id)!!.updatedAt, modifie)
            assertEquals(507, post("/api/creer", JSONObject().put("type", "note").put("titre", "Neuve").toString()).first)

            liberer()
            assertEquals(200, enregistrer(note, modifie, "trop").first)
            assertTrue(java.io.File(app.filesDir, "36note.json").readText().contains("trop"))
        } finally {
            liberer()
        }
    }

    @Test
    fun `une ecriture dont la reponse s'est perdue peut etre refaite, par la meme page seulement`() {
        val note = creerNoteEnClair("Journal", texte = "début")
        val base = note.updatedAt
        Thread.sleep(5)
        assertEquals(200, enregistrer(note, base, "un", page = "page-1").first)
        assertEquals("Réponse perdue : la page repart de l'ancienne date", 200, enregistrer(note, base, "un deux", page = "page-1").first)
        assertEquals("un deux", texteDe(note))
        assertEquals("Un autre onglet n'a pas vu ce texte", 409, enregistrer(note, base, "autre", page = "page-2").first)
        Thread.sleep(5)
        app.repository.updateItem(note.id) { it.copy(blocks = listOf(it.blocks.first().copy(text = "téléphone"))) }
        assertEquals("Le téléphone a écrit depuis", 409, enregistrer(note, base, "un deux trois", page = "page-1").first)
        assertEquals("téléphone", texteDe(note))
    }

    @Test
    fun `une requete abandonnee qui arrive apres la suivante ne remet pas l'ancien texte`() {
        val note = creerNoteEnClair("Journal", texte = "début")
        val autre = creerNoteEnClair("Autre", texte = "début")
        val base = note.updatedAt
        Thread.sleep(5)
        assertEquals(200, enregistrer(note, base, "un deux", page = "page-1", revision = 9).first)
        assertEquals("Partie avant, arrivée après", 409, enregistrer(note, base, "un", page = "page-1", revision = 4).first)
        assertEquals("un deux", texteDe(note))
        // La même, refaite (réponse perdue), et la suivante passent toujours ; une autre note a son propre fil.
        assertEquals(200, enregistrer(note, base, "un deux", page = "page-1", revision = 9).first)
        assertEquals(200, enregistrer(note, base, "un deux trois", page = "page-1", revision = 10).first)
        assertEquals(200, enregistrer(autre, autre.updatedAt, "x", page = "page-1", revision = 3).first)
        // Une page d'avant n'envoie pas `revision` : rien ne change pour elle.
        assertEquals(200, enregistrer(autre, autre.updatedAt, "x y", page = "page-1").first)
        assertEquals("x y", texteDe(autre))
    }

    private fun blocNeuf(texte: String) = JSONArray()
        .put(JSONObject().put("id", java.util.UUID.randomUUID().toString()).put("type", "TEXT").put("text", texte))

    /** Le connecteur IA déjà installé prend 507 pour un échec et recommence : tout serait en double. */
    @Test
    fun `telephone plein, un ajout ou une creation recommences ne se font qu'une fois`() {
        val note = creerNoteEnClair("Courses", texte = "pain")
        // Les blocs portent un identifiant tiré à chaque essai.
        fun ajout(texte: String) = post("/api/ajouter", JSONObject().put("id", note.id).put("position", "fin").put("blocs", blocNeuf(texte)).toString())
        fun creation() = post("/api/creer", JSONObject().put("type", "note").put("titre", "Neuve").put("blocs", blocNeuf("x")).toString())
        fun textes() = app.access.blocksOf(app.repository.find(note.id)!!)!!.map { it.text }
        fun neuves() = app.repository.items.value.count { it.title == "Neuve" }

        val liberer = remplir()
        try {
            repeat(3) { assertEquals(507, ajout("lait").first) }
            assertEquals(listOf("pain", "lait"), textes())
            assertEquals("Un autre ajout n'est pas une répétition", 507, ajout("œufs").first)
            assertEquals(listOf("pain", "lait", "œufs"), textes())
            val ids = List(3) { creation() }.map { (statut, corps) -> assertEquals(507, statut); JSONObject(corps).getString("id") }
            assertEquals(1, neuves())
            assertEquals("Toutes les réponses nomment la note créée", 1, ids.toSet().size)
        } finally {
            liberer()
        }
        assertEquals(200, ajout("lait").first)
        assertEquals(200, creation().first)
        assertEquals(listOf("pain", "lait", "œufs"), textes())
        assertEquals(1, neuves())
        // Écrite et annoncée : la même demande est de nouveau une demande.
        assertEquals(200, ajout("lait").first)
        assertEquals(200, creation().first)
        assertEquals(listOf("pain", "lait", "œufs", "lait"), textes())
        assertEquals(2, neuves())
    }

    @Test
    fun `telephone plein, une note creee puis supprimee se recree`() {
        val liberer = remplir()
        try {
            fun creation() = JSONObject(post("/api/creer", JSONObject().put("type", "note").put("titre", "Neuve").toString()).second).getString("id")
            val premiere = creation()
            app.repository.delete(premiere)
            assertTrue(creation() != premiere)
            assertEquals(1, app.repository.items.value.count { it.title == "Neuve" })
        } finally {
            liberer()
        }
    }

    /** La clé s'en va entre le contrôle du verrou et l'écriture, comme si l'on reverrouillait à cet instant. */
    private fun retirerLaCle(id: String) {
        val champ = com.note36.app.data.NoteAccess::class.java.getDeclaredField("keys").apply { isAccessible = true }
        (champ.get(app.access) as MutableMap<*, *>).remove(id)
    }

    @Test
    fun `coffre referme pendant une ecriture, la reponse ne dit pas ok`() {
        val (dossier, note) = coffreVerrouille(secret = "SECRET")
        ouvrir(dossier.id, "motdepasse36")
        val item = app.repository.find(note.id)!!
        app.access.blocksOf(item)
        retirerLaCle(dossier.id)

        val (statut, corps) = post(
            "/api/note",
            JSONObject().put("id", note.id).put("base", item.updatedAt).put("blocs", blocsJson("jamais écrit")).toString()
        )
        assertEquals(corps, 423, statut)
        assertEquals("Rien n'a été écrit", item.encrypted, app.repository.find(note.id)!!.encrypted)
    }

    @Test
    fun `coffre referme pendant une creation, aucune note n'y nait en clair`() {
        val (dossier, _) = coffreVerrouille(secret = "SECRET")
        ouvrir(dossier.id, "motdepasse36")
        retirerLaCle(dossier.id)
        val avant = app.repository.items.value.size
        val (statut, corps) = post(
            "/api/creer",
            JSONObject().put("parent", dossier.id).put("type", "note").put("titre", "Neuve").put("blocs", blocsJson("en clair")).toString()
        )
        assertEquals(corps, 423, statut)
        assertEquals(avant, app.repository.items.value.size)
    }

    // ------------------------------------------------------------ extinction, machines sans code

    @Test
    fun `une page sans personne devant sonde sans repousser l'extinction du pont`() {
        val avant = appairage.derniereActivite()
        Thread.sleep(20)
        assertEquals(200, get("/api/arbre", entetes = mapOf("X-36-Veille" to "1")).first)
        assertEquals("Un onglet oublié ne tient pas le pont ouvert", avant, appairage.derniereActivite())
        assertEquals(200, get("/api/arbre").first)
        assertTrue("Une vraie requête, si", appairage.derniereActivite() > avant)
    }

    @Test
    fun `deconnecter tous les navigateurs ne fait pas passer le pont pour inutilise`() {
        appairage.toutRevoquer()
        assertTrue(System.currentTimeMillis() - appairage.derniereActivite() < 10_000)
    }

    @Test
    fun `un JSON imbrique sans fin est refuse, l'application reste debout`() {
        val tombes = java.util.Collections.synchronizedList(mutableListOf<Throwable>())
        val precedent = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { _, e -> tombes += e }
        try {
            val statut = runCatching { post("/api/appairer", "[".repeat(100_000)).first }.getOrDefault(0)
            assertEquals("Un fil est tombé, donc l'application", emptyList<String>(), tombes.map { it.javaClass.simpleName })
            assertTrue("statut $statut", statut == 400 || statut == 500)
            assertEquals(200, get("/api/arbre").first)
        } finally {
            Thread.setDefaultUncaughtExceptionHandler(precedent)
        }
    }

    @Test
    fun `une grande image annoncee sans jeton est refusee sans attendre ses octets`() {
        Socket("127.0.0.1", port).use { prise ->
            prise.soTimeout = 3000
            prise.getOutputStream().write(
                ("POST /api/image HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n" +
                    "Content-Length: 20000000\r\n\r\n").toByteArray()
            )
            val reponse = runCatching { prise.getInputStream().bufferedReader().readLine() }.getOrElse { it.javaClass.simpleName }
            assertEquals("La mémoire ne se réserve pas sans jeton", "HTTP/1.1 400 Bad Request", reponse)
        }
        val routeur = WebRouter(app, appairage)
        assertTrue(routeur.grosCorpsImageAdmis(mapOf("x-36-jeton" to jeton)))
        assertFalse(routeur.grosCorpsImageAdmis(mapOf("x-36-jeton" to "invente")))
        assertFalse(routeur.grosCorpsImageAdmis(emptyMap()))
    }

    /** Envoie [taille] octets en marquant une pause plus longue que le budget d'une requête ordinaire. */
    private fun envoiLent(budgetMs: Long, taille: Int, jeton: String? = null): Int {
        val libre = ServerSocket(0).use { it.localPort }
        val lent = HttpServer(
            libre, grosCorpsSync = { _, _ -> true }, grosCorpsImage = { it["x-36-jeton"] == "bon" }, budgetMs = budgetMs
        ) { HttpResponse.json("{}") }
        lent.start()
        try {
            val connexion = URL("http://127.0.0.1:$libre/api/sync/appliquer").openConnection() as HttpURLConnection
            connexion.requestMethod = "POST"
            connexion.doOutput = true
            connexion.setFixedLengthStreamingMode(taille)
            jeton?.let { connexion.setRequestProperty("X-36-Jeton", it) }
            return runCatching {
                connexion.outputStream.use {
                    it.write(ByteArray(taille / 2))
                    it.flush()
                    Thread.sleep(budgetMs * 2)
                    it.write(ByteArray(taille / 4))
                    it.flush()
                    Thread.sleep(100)
                    it.write(ByteArray(taille - taille / 2 - taille / 4))
                }
                connexion.responseCode
            }.getOrDefault(0)
        } finally {
            lent.stop()
        }
    }

    @Test
    fun `un gros envoi admis a le temps de passer sur une liaison lente, un petit garde son budget`() {
        assertEquals("4,5 Mo", 200, envoiLent(budgetMs = 400, taille = 4_500_000))
        assertTrue("Un petit corps qui traîne libère son fil", envoiLent(budgetMs = 400, taille = 40_000) != 200)
    }

    /** Une photo de 2,6 Mo, en Bluetooth : sous les 4 Mio, elle avait vingt secondes en tout. */
    @Test
    fun `avec un jeton, un corps moyen a aussi le temps de passer`() {
        assertEquals("Jeton valide", 200, envoiLent(budgetMs = 400, taille = 400_000, jeton = "bon"))
        assertTrue("Sans jeton, le budget reste court", envoiLent(budgetMs = 400, taille = 400_000, jeton = "invente") != 200)
    }

    /** Un enregistrement qui se réessaie dans un onglet oublié ne tient pas le pont allumé. */
    @Test
    fun `admettre un corps ne compte pas comme un geste quand la page dit que personne n'est devant`() {
        val routeur = WebRouter(app, appairage)
        val avant = appairage.derniereActivite()
        Thread.sleep(20)
        assertTrue(routeur.grosCorpsImageAdmis(mapOf("x-36-jeton" to jeton, "x-36-veille" to "1")))
        assertEquals(avant, appairage.derniereActivite())
        assertTrue(routeur.grosCorpsImageAdmis(mapOf("x-36-jeton" to jeton)))
        assertTrue(appairage.derniereActivite() > avant)
    }

    private fun creerDossier(titre: String): Item {
        val maintenant = System.currentTimeMillis()
        val item = Item(
            type = ItemType.FOLDER,
            title = titre,
            createdAt = maintenant,
            updatedAt = maintenant
        )
        app.repository.upsert(item)
        return item
    }

    private fun creerNoteEnClair(titre: String, parent: String? = null, texte: String = ""): Item {
        val maintenant = System.currentTimeMillis()
        val item = Item(
            parentId = parent,
            type = ItemType.NOTE,
            title = titre,
            createdAt = maintenant,
            updatedAt = maintenant,
            blocks = listOf(Block(type = BlockType.TEXT, text = texte))
        )
        app.repository.upsert(item)
        return item
    }

    /** Un dossier protégé contenant une note chiffrée, le tout refermé. */
    private fun coffreVerrouille(secret: String): Pair<Item, Item> {
        val (info, cle) = Crypto.createLock("motdepasse36")
        val dossier = creerDossier("Coffre")
        app.repository.updateItem(dossier.id) {
            it.copy(lock = info, lockOwnerId = dossier.id)
        }
        val blocs = listOf(Block(type = BlockType.TEXT, text = secret))
        val note = creerNoteEnClair("Secret", parent = dossier.id)
        app.repository.updateItem(note.id) {
            it.copy(
                lockOwnerId = dossier.id,
                blocks = emptyList(),
                encrypted = app.access.encodeBlocks(cle, blocs)
            )
        }
        // Aucune clé en mémoire : le coffre est fermé, exactement comme au lancement.
        app.access.closeAll()
        return app.repository.find(dossier.id)!! to app.repository.find(note.id)!!
    }

    private fun ouvrir(id: String, motDePasse: String) {
        val verrou = app.repository.find(id)!!.lock!!
        val cle = Crypto.verify(verrou, motDePasse)
        assertNotNull("Le mot de passe du test doit être le bon", cle)
        app.access.open(id, cle!!)
    }

    /** La fiche si elle est listée, `null` sinon — sans faire échouer le test. */
    private fun fichePeutEtreAbsente(corpsArbre: String, id: String): JSONObject? {
        val items = JSONObject(corpsArbre).getJSONArray("items")
        for (index in 0 until items.length()) {
            val fiche = items.getJSONObject(index)
            if (fiche.getString("id") == id) return fiche
        }
        return null
    }

    private fun fiche(corpsArbre: String, id: String): JSONObject {
        val items = JSONObject(corpsArbre).getJSONArray("items")
        for (index in 0 until items.length()) {
            val fiche = items.getJSONObject(index)
            if (fiche.getString("id") == id) return fiche
        }
        throw AssertionError("Élément $id absent de l'arborescence")
    }

    private fun get(
        chemin: String,
        entetes: Map<String, String> = emptyMap(),
        jetonPresente: Boolean = true
    ): Pair<Int, String> {
        val connexion = URL("http://127.0.0.1:$port$chemin").openConnection() as HttpURLConnection
        if (jetonPresente) connexion.setRequestProperty("X-36-Jeton", jeton)
        entetes.forEach { (cle, valeur) -> connexion.setRequestProperty(cle, valeur) }
        return lire(connexion)
    }

    private fun post(
        chemin: String,
        corps: String,
        type: String = "application/json"
    ): Pair<Int, String> {
        val connexion = URL("http://127.0.0.1:$port$chemin").openConnection() as HttpURLConnection
        connexion.requestMethod = "POST"
        connexion.doOutput = true
        connexion.setRequestProperty("Content-Type", type)
        connexion.setRequestProperty("X-36-Jeton", jeton)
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

    /**
     * Requête écrite à la main : seule façon de poser un en-tête `Host` que
     * `HttpURLConnection` refuse de laisser choisir.
     */
    private fun statutBrut(methode: String, chemin: String, hote: String): Int {
        Socket("127.0.0.1", port).use { prise ->
            val requete = buildString {
                append("$methode $chemin HTTP/1.1\r\n")
                append("Host: $hote\r\n")
                append("X-36-Jeton: $jeton\r\n")
                append("Connection: close\r\n\r\n")
            }
            prise.getOutputStream().write(requete.toByteArray(Charsets.UTF_8))
            prise.getOutputStream().flush()
            val premiere = prise.getInputStream().bufferedReader().readLine().orEmpty()
            return premiere.split(' ').getOrNull(1)?.toIntOrNull() ?: 0
        }
    }
}
