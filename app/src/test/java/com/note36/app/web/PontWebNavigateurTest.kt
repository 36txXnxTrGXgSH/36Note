package com.note36.app.web

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.TableData
import com.note36.app.data.ItemType
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.net.ServerSocket
import java.util.concurrent.TimeUnit

/**
 * Le pont web, vu par un **vrai navigateur**.
 *
 * ## Pourquoi ce test existe
 * Les tests HTTP envoient une requête bien élevée, une à la fois, et concluent que le serveur va
 * bien. Un navigateur, lui, ouvre plusieurs connexions de front, en **préconnecte** d'autres sans
 * rien envoyer dedans, applique la politique de sécurité du contenu et exécute le JavaScript.
 * Dans 36Messages, cet écart a produit le pire des symptômes — « je mets le code et il ne se
 * passe rien » — pendant que dix-huit tests unitaires passaient au vert.
 *
 * ## Et surtout : il interroge l'écran, pas l'intention du code
 * Le pilote ne lit jamais `element.hidden` : il mesure `getComputedStyle().display` et un
 * rectangle non vide. C'est la seule façon d'attraper la classe de bogue qui a coûté le plus cher
 * — un attribut correctement posé, annulé par une règle de style de la page.
 *
 * ## Il s'abstient plutôt que d'échouer
 * Node et Playwright ne sont pas des dépendances du projet Android. Quand ils manquent, le test
 * s'abstient — mais l'abstention est bruyante et le motif est affiché : un test qui s'abstient en
 * silence est un test qui ment, et c'est arrivé pendant trois versions à 36Messages parce que le
 * chemin cherché n'existait sur aucune machine Windows.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class PontWebNavigateurTest {

    private lateinit var app: Note36App
    private var serveur: HttpServer? = null
    private var port = 0

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
        port = ServerSocket(0).use { it.localPort }
    }

    @After
    fun tearDown() {
        serveur?.stop()
        serveur = null
    }

    @Test
    fun `un vrai navigateur s'appaire, ouvre une note, la modifie, et ne voit pas le coffre`() {
        val pilote = pilote("pilote-navigateur.js") ?: return

        // Le texte porte une adresse : le pilote vérifie qu'elle devient un lien cliquable,
        // et non une simple suite de caractères comme avant la 1.4.
        val note = ajouterNote("Liste de courses", "pain et café sur https://exemple.fr/liste")
        ajouterTableau(note)
        ajouterImage(note)
        ajouterCoffreFerme()

        val appairage = Pairing()
        val routeur = WebRouter(app, appairage)
        serveur = HttpServer(port) { routeur.traiter(it) }.also { it.start() }

        // Un vrai fichier sur le disque : c'est ce que le sélecteur du système remettrait au
        // navigateur, et ce que `setInputFiles` lui donne.
        val fichierImage = File.createTempFile("36note-test", ".jpg").apply {
            writeBytes(android.util.Base64.decode(JPEG_1x1, android.util.Base64.DEFAULT))
            deleteOnExit()
        }

        val nouveauTexte = "corrigé depuis le navigateur"
        val sortie = lancer(pilote, port, appairage.code, nouveauTexte, fichierImage.absolutePath)
            ?: return

        assertTrue(
            "L'écran n'a pas changé après la saisie du code — c'est exactement le symptôme « il " +
                "ne se passe rien ». Sortie du pilote :\n$sortie",
            sortie.contains("RESULTAT: APPAIRE")
        )
        assertTrue(
            "L'éditeur ne s'est pas affiché au clic sur la note. Sortie :\n$sortie",
            sortie.contains("EDITEUR: OUI")
        )
        assertTrue(
            "Le navigateur n'a pas reçu le contenu de la note. Sortie :\n$sortie",
            sortie.contains("TEXTE: pain et café")
        )
        assertTrue(
            "L'adresse doit devenir un lien cliquable, comme dans l'application : " + sortie,
            sortie.contains("LIEN: https://exemple.fr/liste")
        )
        assertTrue(
            "L'image doit être chargée ET décodée par le navigateur — seule preuve que le jeton " +
                "a voyagé avec la requête, qu'un <img src> nu n'aurait pas porté : " + sortie,
            sortie.contains("IMAGE: 1x1")
        )
        assertTrue(
            "Le navigateur doit pouvoir AJOUTER une image : la note doit en compter deux. " + sortie,
            sortie.contains("ENVOI: 2")
        )
        assertTrue(
            "La poignée doit répondre au glissement et réduire l'image. " + sortie,
            sortie.contains("TAILLE: ") && !sortie.contains("TAILLE: 100 %")
        )
        assertTrue(
            "La page n'a jamais annoncé l'enregistrement. Sortie :\n$sortie",
            sortie.contains("ENREGISTRE: OUI")
        )
        assertTrue(
            "Le « + » sous « Alice » doit insérer une ligne entre Alice et Bob : $sortie",
            sortie.contains("TABLEAU: Nom|Alice||Bob")
        )
        assertTrue(
            "Le « + » entre les deux colonnes doit insérer une colonne au milieu : $sortie",
            sortie.contains("COLONNES: Nom||Âge")
        )
        assertTrue(
            "Le contenu d'un coffre fermé ne doit jamais apparaître dans la page. Sortie :\n$sortie",
            sortie.contains("COFFRE: ferme")
        )
        assertTrue(
            "Aucune erreur de console ne doit apparaître (politique de sécurité, script " +
                "bloqué…). Sortie :\n$sortie",
            !sortie.contains("SOUCIS:")
        )

        // Et la preuve côté téléphone : la modification faite dans le navigateur est bien
        // arrivée jusqu'au dépôt, l'image envoyée y a un fichier, et la largeur a été réduite.
        val relue = app.repository.find(note.id)!!
        val blocs = app.access.blocksOf(relue)!!
        assertEquals(nouveauTexte, blocs.first().text)

        val images = blocs.filter { it.type == BlockType.IMAGE }
        assertEquals("L'image envoyée depuis le navigateur doit exister sur le téléphone", 2, images.size)
        images.forEach { bloc ->
            assertNotNull(ImageStore.lireChiffre(app, bloc.image!!.id))
        }
        assertEquals(
            listOf("Nom", "Alice", "", "Bob"),
            blocs.first { it.type == BlockType.TABLE }.table!!.rows.map { it[0] }
        )
        assertEquals(listOf("Nom", "", "Âge"), blocs.first { it.type == BlockType.TABLE }.table!!.rows[0])
        assertTrue(
            "Le glissement doit avoir réduit l'image, et l'avoir enregistré",
            images.any { it.image!!.scale < 0.99f }
        )
    }

    // ------------------------------------------------------------ utilitaires

    private fun ajouterNote(titre: String, texte: String): Item {
        val maintenant = System.currentTimeMillis()
        val item = Item(
            type = ItemType.NOTE,
            title = titre,
            createdAt = maintenant,
            updatedAt = maintenant,
            blocks = listOf(Block(id = "bloc-1", type = BlockType.TEXT, text = texte))
        )
        app.repository.upsert(item)
        return item
    }

    /**
     * Ajoute une vraie image — un JPEG de 1×1 pixel — à la note.
     *
     * Un JPEG **valide**, et non des octets quelconques : c'est ce qui permet au pilote de
     * vérifier que le navigateur l'a réellement décodée (`naturalWidth`). Se contenter de la
     * présence d'une balise `<img>` ne prouverait rien : elle existe aussi quand le chargement
     * échoue.
     */
    private fun ajouterTableau(note: Item) {
        val blocs = app.access.blocksOf(app.repository.find(note.id)!!)!!
        val tableau = TableData(rows = listOf(listOf("Nom", "Âge"), listOf("Alice", "30"), listOf("Bob", "25")))
        app.access.stageBlocks(note.id, blocs + Block(id = "bloc-tableau", type = BlockType.TABLE, table = tableau))
    }

    private fun ajouterImage(note: Item) {
        val octets = android.util.Base64.decode(JPEG_1x1, android.util.Base64.DEFAULT)
        val cle = ByteArray(32).also { java.security.SecureRandom().nextBytes(it) }
        val reference = ImageRef(id = "img-test", key = Crypto.b64(cle), width = 1, height = 1)
        ImageStore.fichier(app, reference.id)
            .writeText(Crypto.encrypt(Crypto.keyFromBytes(cle), octets))

        val blocs = app.access.blocksOf(app.repository.find(note.id)!!)!!
        app.access.stageBlocks(
            note.id,
            blocs + Block(id = "bloc-image", type = BlockType.IMAGE, image = reference, text = "vignette")
        )
    }

    /** Un dossier protégé et refermé, dont le contenu ne doit apparaître nulle part. */
    private fun ajouterCoffreFerme() {
        val (info, cle) = Crypto.createLock("motdepasse36")
        val maintenant = System.currentTimeMillis()
        val coffre = Item(
            type = ItemType.FOLDER,
            title = "Coffre",
            createdAt = maintenant,
            updatedAt = maintenant,
            lock = info,
            lockOwnerId = null
        )
        app.repository.upsert(coffre.copy(lockOwnerId = coffre.id))
        val secret = listOf(Block(type = BlockType.TEXT, text = "SECRET-DU-COFFRE"))
        app.repository.upsert(
            Item(
                parentId = coffre.id,
                type = ItemType.NOTE,
                title = "Codes",
                createdAt = maintenant,
                updatedAt = maintenant,
                lockOwnerId = coffre.id,
                encrypted = app.access.encodeBlocks(cle, secret)
            )
        )
        // Aucune clé en mémoire : le coffre est fermé, comme au lancement de l'application.
        app.access.closeAll()
    }

    private fun pilote(nom: String): File? {
        val fichier = File("src/test/resources/$nom")
        assumeTrue("Pilote de navigateur absent : $nom", fichier.exists())
        assumeTrue("Node absent (NODE_BIN non défini et introuvable sur le PATH)", NODE != null)
        assumeTrue("Playwright absent (PONTWEB_MODULES non défini)", MODULES != null)
        return fichier
    }

    private fun lancer(
        pilote: File,
        port: Int,
        code: String,
        texte: String,
        image: String? = null
    ): String? = try {
        val processus = ProcessBuilder(
            listOfNotNull(NODE!!.absolutePath, pilote.absolutePath, port.toString(), code, texte, image)
        )
            .redirectErrorStream(true)
            .also { it.environment()["NODE_PATH"] = MODULES!!.absolutePath }
            .start()
        val sortie = processus.inputStream.bufferedReader().readText()
        processus.waitFor(120, TimeUnit.SECONDS)
        println(sortie)
        sortie
    } catch (e: Exception) {
        assumeTrue("Navigateur non lançable : ${e.message}", false)
        null
    }

    private companion object {

        /** Le plus petit JPEG valide qui soit : 1×1 pixel. */
        const val JPEG_1x1 = "/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AKp//2Q=="


        /*
         * ⚠️ Où sont Node et Playwright — **sans supposer un système**.
         *
         * 36Messages cherchait `/usr/bin/node` et `/tmp/pontweb/node_modules` : deux chemins qui
         * n'existent sur aucune machine Windows. Ses quatre tests navigateur s'y abstenaient donc
         * en permanence, en annonçant « Node absent » alors que Node était installé — le défaut
         * se cachait dans le test chargé de démasquer les autres.
         *
         * Deux variables d'environnement priment (`NODE_BIN`, `PONTWEB_MODULES`) ; à défaut, on
         * cherche `node` sur le PATH et les modules dans le dossier temporaire du système.
         */
        private val NODE: File? = trouverNode()
        private val MODULES: File? = trouverModules()

        private fun trouverNode(): File? {
            System.getenv("NODE_BIN")?.let { declare ->
                val fichier = File(declare)
                if (fichier.isFile) return fichier
            }
            val windows = System.getProperty("os.name").orEmpty().startsWith("Windows", true)
            val noms = if (windows) listOf("node.exe", "node.cmd") else listOf("node")
            for (dossier in (System.getenv("PATH") ?: "").split(File.pathSeparatorChar)) {
                if (dossier.isBlank()) continue
                for (nom in noms) {
                    val candidat = File(dossier, nom)
                    if (candidat.isFile) return candidat
                }
            }
            return listOf("/usr/bin/node", "/usr/local/bin/node")
                .map(::File).firstOrNull { it.isFile }
        }

        private fun trouverModules(): File? {
            System.getenv("PONTWEB_MODULES")?.let { declare ->
                val dossier = File(declare)
                if (dossier.isDirectory) return dossier
            }
            return listOf(
                File("/tmp/pontweb/node_modules"),
                File(System.getProperty("java.io.tmpdir") ?: ".", "pontweb/node_modules")
            ).firstOrNull { it.isDirectory }
        }
    }
}
