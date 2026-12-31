package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.net.ServerSocket
import java.util.concurrent.TimeUnit

/**
 * Ce qui est tapé dans le navigateur ne se perd pas, et une note reverrouillée n'y reste pas :
 * dans un **vrai Chromium** (`src/test/resources/pilote-saisie-cdp.js`), sur le vrai serveur
 * Kotlin.
 *
 * Aucun test HTTP ne le voit : le serveur répondait juste (409, 423, 401) et c'est la page qui
 * jetait le texte ensuite. Le pilote demande donc au téléphone, en cours de route, de couper la
 * liaison, de modifier la note, de reverrouiller — voir [repondre].
 *
 * Il s'abstient, en le disant, sans Node 22+ (`NODE_BIN`) ou sans Chromium (`CHROMIUM`). Toutes
 * les données sont inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SaisieNavigateurTest {

    private lateinit var app: Note36App
    private val appairage = Pairing()
    private var serveur: HttpServer? = null
    private var port = 0
    private lateinit var routeur: WebRouter

    /** Attente avant de servir chaque adresse, en millisecondes : une liaison lente. */
    private val retards = java.util.concurrent.ConcurrentHashMap<String, Long>()

    private val fichier get() = File(app.filesDir, "36note.json")

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
        routeur = WebRouter(app, appairage)
        port = ServerSocket(0).use { it.localPort }
        demarrer()
    }

    @After
    fun tearDown() {
        serveur?.stop()
        if (fichier.isDirectory) fichier.deleteRecursively()
        app.access.closeAll()
    }

    private fun demarrer() {
        serveur = HttpServer(port) { requete ->
            Thread.sleep(retards["${requete.method} ${requete.path}"] ?: 0L)
            routeur.traiter(requete)
        }.also { it.start() }
    }

    private fun note(titre: String, vararg textes: String): Item {
        val maintenant = System.currentTimeMillis()
        val item = Item(
            type = ItemType.NOTE, title = titre, createdAt = maintenant, updatedAt = maintenant,
            blocks = textes.mapIndexed { i, t -> Block(id = "bloc$i", text = t) }
        )
        app.repository.upsert(item)
        return item
    }

    /** Une note qui porte elle-même un mot de passe, ouverte sur le téléphone. */
    private fun noteProtegee(titre: String, texte: String): Item {
        val (verrou, cle) = Crypto.createLock("motdepasse36")
        val item = note(titre, texte)
        app.repository.updateItem(item.id) {
            it.copy(lock = verrou, lockOwnerId = item.id, blocks = emptyList(), encrypted = app.access.encodeBlocks(cle, it.blocks))
        }
        app.access.open(item.id, cle)
        return item
    }

    private fun texte(item: Item): String =
        app.repository.find(item.id)?.let { app.access.blocksOf(it) }?.firstOrNull()?.text ?: "(illisible)"

    /** Ce que le pilote demande au téléphone, sur la note du scénario. */
    private fun repondre(demande: String, item: Item): String {
        val mot = demande.substringBefore(' ')
        val reste = demande.substringAfter(' ', "")
        when (mot) {
            "texte" -> return texte(item)
            "blocs" -> return app.access.blocksOf(app.repository.find(item.id)!!)!!
                .joinToString("|") { it.text.replace('\u00A0', '·') }
            "images" -> return app.access.blocksOf(app.repository.find(item.id)!!)!!
                .count { it.type == BlockType.IMAGE }.toString()
            "copie" -> return app.repository.items.value.firstOrNull { it.title.startsWith(item.title) && it.id != item.id }
                ?.let(::texte) ?: "aucune"
            "combien" -> return app.repository.items.value.count { it.title.startsWith(reste) }.toString()
            "cellules" -> return app.access.blocksOf(app.repository.find(item.id)!!)!!.firstNotNullOf { it.table }
                .rows.joinToString("|") { it.joinToString(";") }
            "garnir" -> repeat(reste.toInt()) { note("Titre assez long pour peser ".repeat(6) + it) }
            // Attente en ms, puis l'adresse (« POST /api/note » par défaut).
            "retard" -> retards[reste.substringAfter(' ', "POST /api/note")] = reste.substringBefore(' ').toLong()
            "retard-image" -> retards["POST /api/image"] = reste.toLong()
            "couper" -> serveur?.stop()
            "retablir" -> demarrer()
            "ecrire" -> {
                val blocs = app.access.blocksOf(app.repository.find(item.id)!!)!!
                app.access.stageBlocks(item.id, blocs.mapIndexed { i, b -> if (i == 0) b.copy(text = reste) else b })
            }
            "supprimer" -> app.repository.delete(item.id)
            "revoquer" -> {
                appairage.toutRevoquer()
                return appairage.code
            }
            "reverrouiller" -> app.access.close(item.id)
            "rouvrir" -> app.access.open(item.id, Crypto.verify(app.repository.find(item.id)!!.lock!!, "motdepasse36")!!)
            "activite" -> return (System.currentTimeMillis() - appairage.derniereActivite()).toString()
            "plein" -> {
                // Un dossier occupé à la place du fichier : l'écriture échoue comme sur un téléphone plein.
                fichier.delete()
                fichier.mkdirs()
                File(fichier, "occupe").writeText("x")
            }
            "place" -> fichier.deleteRecursively()
            else -> error("Demande inconnue : $demande")
        }
        return "fait"
    }

    /** Lance [scenario] sur [item] et rend ses mesures. */
    private fun piloter(scenario: String, item: Item): Map<String, String> {
        val pilote = File("src/test/resources/pilote-saisie-cdp.js")
        assumeTrue("Pilote absent : ${pilote.path}", pilote.isFile)
        val node = System.getenv("NODE_BIN")?.let(::File)?.takeIf { it.isFile }
        assumeTrue("Node absent (NODE_BIN non défini)", node != null)
        val chromium = System.getenv("CHROMIUM")?.let(::File)?.takeIf { it.isFile }
        assumeTrue("Chromium absent (CHROMIUM non défini)", chromium != null)

        val processus = ProcessBuilder(
            node!!.absolutePath, pilote.absolutePath, port.toString(), appairage.code, chromium!!.absolutePath, scenario
        ).redirectErrorStream(true).also { it.environment()["ELECTRON_RUN_AS_NODE"] = "1" }.start()
        val mesures = LinkedHashMap<String, String>()
        val reponses = processus.outputStream.bufferedWriter()
        processus.inputStream.bufferedReader().forEachLine { ligne ->
            if (ligne.startsWith("DEMANDE: ")) {
                reponses.write(repondre(ligne.removePrefix("DEMANDE: "), item) + "\n")
                reponses.flush()
            } else {
                println("$scenario $ligne")
                mesures[ligne.substringBefore(": ")] = ligne.substringAfter(": ", "")
            }
        }
        assertTrue("Le pilote n'a pas fini à temps", processus.waitFor(120, TimeUnit.SECONDS))
        assertEquals("$mesures", "OK", mesures["FIN"])
        return mesures
    }

    /** Compare d'un coup, pour qu'un échec montre toutes les mesures du scénario. */
    private fun verifier(mesures: Map<String, String>, vararg attendu: Pair<String, String>) =
        assertEquals(attendu.toMap(), attendu.associate { (cle, _) -> cle to mesures[cle] })

    @Test
    fun `un mot tape pendant l'envoi part aussi`() = verifier(
        piloter("pendantEnvoi", note("Journal", "Début")),
        "ECRAN" to "\"Début un deux\"", "STATUT" to "\"Enregistré\"", "TELEPHONE" to "\"Début un deux\""
    )

    @Test
    fun `liaison coupee, la saisie reste a l'ecran et part toute seule au retour`() = verifier(
        piloter("liaisonCoupee", note("Journal", "Début")),
        "STATUT" to "\"Non enregistré\"", "QUESTIONS" to "1", "ECRAN" to "\"Début tapé sans liaison\"",
        "ARRIVE" to "true", "STATUT_FIN" to "\"Enregistré\""
    )

    @Test
    fun `une reponse perdue en route n'est pas prise pour une modification du telephone`() = verifier(
        piloter("reponsePerdue", note("Journal", "Début")),
        "ARRIVE" to "true", "STATUT" to "\"Enregistré\"", "ECRAN" to "\"Début un deux\""
    )

    @Test
    fun `les deux ecrans ont ecrit, rien n'est remplace sans choix et les deux versions se gardent`() = verifier(
        piloter("conflit", note("Journal", "Début")),
        "STATUT" to "\"Non enregistré\"", "ECRAN_APRES_GRAS" to "\"Début version du PC\"",
        "QUESTIONS" to "2", "ECRAN_REFUS" to "\"Début version du PC\"",
        "ECRAN_FIN" to "\"Version du téléphone\"", "TELEPHONE" to "\"Version du téléphone\"",
        "COPIE" to "\"Début version du PC\""
    )

    @Test
    fun `abandonner sa saisie reste possible, sur demande`() = verifier(
        piloter("abandon", note("Journal", "Début")),
        "ECRAN" to "\"Version du téléphone\"", "ARRIVE" to "true", "COPIE" to "\"aucune\""
    )

    @Test
    fun `note supprimee sur le telephone, la saisie se garde dans une copie`() = verifier(
        piloter("supprimee", note("Journal", "Début")),
        "STATUT" to "\"Non enregistré\"", "ECRAN" to "\"Début à garder\"", "COPIE" to "\"Début à garder\""
    )

    @Test
    fun `session expiree, la saisie attend le nouveau code puis s'enregistre`() = verifier(
        piloter("sessionExpiree", note("Journal", "Début")),
        "ECRAN_CODE" to "false", "ECRAN" to "\"Début avant\"", "STATUT" to "\"Enregistré\"",
        "TELEPHONE" to "\"Début avant après\""
    )

    @Test
    fun `coffre referme, la note quitte aussi un onglet cache, qui ne garde pas le pont ouvert`() {
        val mesures = piloter("reverrouillee", noteProtegee("Coffre à secrets", "SECRET"))
        verifier(mesures, "AVANT" to "true", "APRES" to "false", "MEMOIRE" to "true")
        val age = mesures.getValue("ACTIVITE_ONGLET_CACHE").toLong()
        assertTrue("Un onglet caché qui sonde n'est pas une activité ($age ms)", age > 8000)
    }

    @Test
    fun `pont coupe, une note protegee ne reste pas a l'ecran`() = verifier(
        piloter("pontCoupe", noteProtegee("Coffre à secrets", "SECRET")),
        "APRES" to "false"
    )

    @Test
    fun `coffre referme pendant la frappe, la saisie est masquee puis part a la reouverture`() = verifier(
        piloter("reverrouilleeEnSaisie", noteProtegee("Coffre à secrets", "SECRET")),
        "MASQUEE" to "true", "AVERTIT" to "true", "ARRIVE" to "true", "ECRAN" to "\"SECRET et la suite\""
    )

    @Test
    fun `telephone plein, la page ne dit pas Enregistre, puis reessaie`() = verifier(
        piloter("telephonePlein", note("Journal", "Début")),
        "STATUT" to "\"Non enregistré\"", "STATUT_FIN" to "\"Enregistré\"", "TELEPHONE" to "\"Début sans place\""
    )

    @Test
    fun `taper pendant l'envoi d'une photo ne perd rien`() = verifier(
        piloter("photo", note("Journal", "Début")),
        "GARDE" to "true", "ECRAN" to "\"Début avant pendant après\"", "STATUT" to "\"Enregistré\"",
        "TELEPHONE" to "true", "IMAGE" to "\"1\""
    )

    @Test
    fun `taper pendant l'envoi d'une photo puis quitter la note ne perd rien`() = verifier(
        piloter("photoQuittee", note("Journal", "Début")),
        "ARRIVE" to "true", "QUITTEE" to "true", "QUESTIONS" to "0"
    )

    @Test
    fun `coffre referme pendant l'envoi d'une photo, ce qui a ete tape revient avec la note`() = verifier(
        piloter("photoReverrouillee", noteProtegee("Coffre à secrets", "SECRET")),
        "MASQUEE" to "true", "ARRIVE" to "true", "QUESTIONS" to "0"
    )

    @Test
    fun `redimensionner une image ne masque pas une modification du telephone`() {
        val item = note("Journal", "Début")
        val image = com.note36.app.data.ImageRef(id = "img-essai", key = Crypto.b64(ByteArray(32)), width = 400, height = 300)
        app.repository.updateItem(item.id) { it.copy(blocks = it.blocks + Block(id = "photo", type = BlockType.IMAGE, image = image)) }
        verifier(
            piloter("redimensionner", item),
            "STATUT" to "\"Non enregistré\"", "TELEPHONE" to "\"Ajout du téléphone\""
        )
    }

    @Test
    fun `note reverrouillee, le mot recopie dans la recherche part avec elle`() {
        note("Journal", "Début")
        verifier(
            piloter("recherche", noteProtegee("Coffre à secrets", "SECRET")),
            "AVANT" to "true", "APRES" to "false", "PANNEAU" to "false"
        )
    }

    @Test
    fun `composer un mot pendant l'envoi d'une photo ne fait pas de faux conflit`() = verifier(
        piloter("composition", note("Journal", "Début")),
        "ECRAN" to "\"Début un mot composé, le dernier\"", "STATUT" to "\"Enregistré\"",
        "TELEPHONE" to "\"Début un mot composé, le dernier\"", "IMAGE" to "\"1\""
    )

    @Test
    fun `composer le titre pendant une operation ne fait pas de faux conflit`() = verifier(
        piloter("compositionTitre", note("Journal", "Début")),
        "TITRE" to "\"Journal été\"", "STATUT" to "\"Enregistré\"", "NOTES" to "\"1\""
    )

    @Test
    fun `mot en cours de composition au depart d'une operation, il est enregistre une seule fois`() = verifier(
        piloter("compositionAvant", note("Journal", "Début")),
        "ECRAN" to "\"Début mi-chemin\"", "STATUT" to "\"Enregistré\"", "TELEPHONE" to "\"Début mi-chemin\""
    )

    @Test
    fun `coller du texte pendant l'envoi d'une photo ne se perd pas`() = verifier(
        piloter("collerPendant", note("Journal", "Début")),
        "TELEPHONE" to "\"Début collé\"", "IMAGE" to "\"1\""
    )

    @Test
    fun `coller une image pendant une operation demande de recommencer`() = verifier(
        piloter("collerImagePendant", note("Journal", "Début")),
        "MESSAGE" to "true", "IMAGE" to "\"1\""
    )

    @Test
    fun `fermer l'onglet pendant l'envoi d'une photo previent`() = verifier(
        piloter("fermerPendant", note("Journal", "Début")),
        "AVERTIT_ENVOI" to "true", "AVERTIT_FRAPPE" to "true", "AVERTIT_FIN" to "false"
    )

    private fun noteAvecTableau(): Item {
        val item = note("Inventaire", "Début")
        val table = com.note36.app.data.TableData(rows = listOf(listOf("Lampe", "neuve"), listOf("Chaise", "usée")), headerRow = false)
        app.repository.updateItem(item.id) { it.copy(blocks = it.blocks + Block(id = "tab", type = BlockType.TABLE, table = table)) }
        return item
    }

    @Test
    fun `taper dans une cellule pendant une mise en forme, le texte y revient`() = verifier(
        piloter("celluleGras", noteAvecTableau()),
        "CELLULES" to "\"Lampe de chevet;neuve|Chaise;usée\"", "QUESTIONS" to "0", "FOCUS" to "\"0:0\""
    )

    @Test
    fun `taper dans une cellule qu'une ligne inseree deplace, le texte la suit`() = verifier(
        piloter("celluleDeplacee", noteAvecTableau()),
        "CELLULES" to "\";|Lampe;neuve|Chaise pliante;usée\"", "QUESTIONS" to "0"
    )

    @Test
    fun `coller une grille dans une cellule, les cellules collees restent choisies`() = verifier(
        piloter("collerGrille", noteAvecTableau()),
        "CELLULES" to "\"a;b|Chaise;usée\"", "CHOISIES" to "2", "VISEES" to "2"
    )

    @Test
    fun `apres un conflit deja signale, un geste refuse redit pourquoi`() = verifier(
        piloter("conflitRappele", note("Journal", "Début")),
        "MESSAGE" to "\"Cette note a aussi été modifiée sur le téléphone\"",
        "MESSAGE_COPIER" to "\"Cette note a aussi été modifiée sur le téléphone\""
    )

    @Test
    fun `telephone plein, garder une copie n'en fait qu'une et quitte la note`() = verifier(
        piloter("conflitTelephonePlein", note("Journal", "Début")),
        "NOTES" to "\"2\"", "COPIE" to "\"Début version du PC\"", "ECRAN" to "\"Version du téléphone\"", "PREVENU" to "true"
    )

    @Test
    fun `telephone plein, une note creee s'ouvre et une note supprimee se ferme`() = verifier(
        piloter("creerSupprimerPlein", note("Journal", "Début")),
        "OUVERTE" to "\"Neuve\"", "NEUVES" to "\"1\"", "FERMEE" to "true", "RESTE" to "\"0\"", "PREVENU" to "true"
    )

    @Test
    fun `premiere lecture trop lente, la page le dit et la liste arrive toute seule`() = verifier(
        piloter("ouvertureLente", note("Journal", "Début")),
        "MESSAGE" to "true", "LISTE" to "true"
    )

    @Test
    fun `page rechargee pendant une coupure, elle reprend sans nouveau code`() = verifier(
        piloter("ouvertureCoupee", note("Journal", "Début")),
        "MESSAGE" to "true", "LISTE" to "true"
    )

    @Test
    fun `une longue liste sur une liaison lente finit par s'afficher`() = verifier(
        piloter("longueListe", note("Journal", "Début")),
        "LISTE" to "true"
    )

    @Test
    fun `une insecable a cote d'un lien ou d'un mot en gras reste, la frappe n'en ajoute pas`() {
        val item = note("Prix", "Voir :\u00A0https://exemple.fr", "«\u00A0mot\u00A0» fin", "abcd")
        app.repository.updateItem(item.id) {
            it.copy(blocks = it.blocks.mapIndexed { i, b ->
                if (i == 0) b else b.copy(spans = listOf(com.note36.app.data.StyleSpan(2, if (i == 1) 5 else 4, bold = true)))
            })
        }
        verifier(piloter("insecablesStylees", item), "TELEPHONE" to "\"Voir :·https://exemple.fr|«·mot·» fin|ab cd x\"")
    }

    @Test
    fun `les espaces insecables d'une note restent, la frappe n'en ajoute pas`() = verifier(
        piloter("insecables", note("Prix", "Total : 12\u00A0000\u00A0€", "suite")),
        "TELEPHONE" to "\"Total : 12·000·€|suite  x y \""
    )
}
