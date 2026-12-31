package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.ImagesRecues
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
import java.security.SecureRandom

/**
 * Les images des notes : chiffrement, sauvegarde, restauration.
 *
 * ## Ce que ces tests protègent
 * Une image est le seul contenu de 36Note qui vive **hors** du fichier de notes. Trois promesses
 * en découlent, et chacune se casse en silence si personne ne la vérifie :
 *
 * 1. le fichier posé sur le disque n'est jamais lisible tel quel ;
 * 2. une sauvegarde `.36note` emporte les images, y compris celles d'un coffre **fermé** ;
 * 3. importer cette sauvegarde les repose, et la note les retrouve.
 *
 * Le décodage d'images n'est pas simulable fidèlement hors d'un appareil : ces tests travaillent
 * donc au niveau des octets chiffrés, qui est justement celui où se joue la sécurité.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ImagesTest {

    private lateinit var app: Note36App

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
    }

    /** Une « image » : des octets quelconques, chiffrés comme le ferait ImageStore. */
    private fun poserImage(contenu: String): ImageRef {
        val cle = ByteArray(32).also { SecureRandom().nextBytes(it) }
        val reference = ImageRef(
            id = "img-" + contenu.hashCode(),
            key = Crypto.b64(cle),
            width = 800,
            height = 600
        )
        val chiffre = Crypto.encrypt(Crypto.keyFromBytes(cle), contenu.toByteArray())
        ImageStore.fichier(app, reference.id).writeText(chiffre)
        return reference
    }

    // ---------------------------------------------------------------- sur le disque

    @Test
    fun `le fichier d'une image n'est jamais lisible tel quel`() {
        val reference = poserImage("OCTETS-SECRETS-DE-LA-PHOTO")
        val surDisque = ImageStore.fichier(app, reference.id).readText()

        assertFalse(
            "Une image posée dans le stockage privé reste chiffrée : c'est ce qui la protège " +
                "d'un indexeur ou d'une galerie qui fouillerait les fichiers",
            surDisque.contains("SECRETS")
        )
        assertEquals(
            "OCTETS-SECRETS-DE-LA-PHOTO",
            ImageStore.lire(app, reference)?.toString(Charsets.UTF_8)
        )
    }

    @Test
    fun `une mauvaise cle ne dechiffre rien, et ne fait pas tomber l'application`() {
        val reference = poserImage("photo")
        val autreCle = ByteArray(32).also { SecureRandom().nextBytes(it) }
        assertNull(ImageStore.lire(app, reference.copy(key = Crypto.b64(autreCle))))
    }

    @Test
    fun `une image absente se signale au lieu de lever`() {
        assertNull(ImageStore.lireChiffre(app, "jamais-vue"))
        assertNull(ImageStore.lire(app, ImageRef(id = "jamais-vue", key = Crypto.b64(ByteArray(32)))))
    }

    // ---------------------------------------------------------------- sauvegarde et restauration

    @Test
    fun `une sauvegarde emporte les images, et l'import les repose`() {
        val reference = poserImage("contenu-de-la-photo")
        val note = Item(
            type = ItemType.NOTE,
            title = "Vacances",
            blocks = listOf(Block(id = "b", type = BlockType.IMAGE, image = reference, text = "la plage")),
            imageIds = listOf(reference.id)
        )

        val fichier = Exporter.toNote36(listOf(note), Exporter.imagesPour(app, listOf(note)).toMap())
        assertTrue("La sauvegarde doit contenir le fichier de l'image", fichier.contains(reference.id))

        // Le téléphone est « réinitialisé » : plus aucune image sur le disque.
        ImageStore.toutEffacer(app)
        assertNull(ImageStore.lireChiffre(app, reference.id))

        assertEquals(
            ImagesRecues.Posees(nouvelles = listOf(reference.id), toutes = true),
            ImagesRecues { fichier.reader() }.poser(app, setOf(reference.id))
        )
        assertEquals(
            "contenu-de-la-photo",
            ImageStore.lire(app, reference)?.toString(Charsets.UTF_8)
        )
    }

    /**
     * Le cas qui justifie le champ `imageIds`.
     *
     * Exporter une sauvegarde ne demande aucun mot de passe. La référence de l'image vit dans le
     * bloc, donc dans le contenu chiffré : sans une liste tenue **en dehors**, l'export serait
     * incapable de savoir quels fichiers accompagnent une note verrouillée, et livrerait une
     * sauvegarde amputée — une perte qu'on ne découvre qu'en restaurant.
     */
    @Test
    fun `un coffre ferme exporte quand meme ses images`() {
        val reference = poserImage("photo-du-coffre")
        val (info, cle) = Crypto.createLock("motdepasse36")
        val coffre = Item(type = ItemType.FOLDER, title = "Coffre")
        app.repository.upsert(coffre.copy(lock = info, lockOwnerId = coffre.id))

        val blocs = listOf(Block(id = "b", type = BlockType.IMAGE, image = reference))
        val note = Item(
            parentId = coffre.id,
            type = ItemType.NOTE,
            title = "Secret",
            lockOwnerId = coffre.id,
            encrypted = app.access.encodeBlocks(cle, blocs),
            imageIds = listOf(reference.id)
        )
        app.repository.upsert(note)
        app.access.closeAll()

        // Personne n'a le mot de passe à cet instant.
        assertNull(app.access.blocksOf(app.repository.find(note.id)!!))

        val tout = app.repository.items.value
        val fichier = Exporter.toNote36(tout, Exporter.imagesPour(app, tout).toMap())

        assertTrue("L'image du coffre doit être dans la sauvegarde", fichier.contains(reference.id))
        assertFalse(
            "Elle doit y être chiffrée : une sauvegarde de coffre reste illisible sans le mot de passe",
            fichier.contains("photo-du-coffre")
        )
    }

    @Test
    fun `reposer une image ne remplace pas celle qui est deja la`() {
        val reference = poserImage("original")
        ImageStore.reposerChiffre(app, reference.id, "contenu-bidon")
        assertEquals(
            "Le même identifiant désigne le même contenu : réécrire ferait perdre l'original " +
                "si l'archive était tronquée",
            "original",
            ImageStore.lire(app, reference)?.toString(Charsets.UTF_8)
        )
    }

    @Test
    fun `la largeur d'affichage survit a l'aller-retour d'une sauvegarde`() {
        val reference = poserImage("photo").copy(scale = 0.45f)
        val note = Item(
            type = ItemType.NOTE,
            title = "Album",
            blocks = listOf(Block(id = "b", type = BlockType.IMAGE, image = reference)),
            imageIds = listOf(reference.id)
        )
        val fichier = Exporter.toNote36(listOf(note), Exporter.imagesPour(app, listOf(note)).toMap())
        val relus = Exporter.parseNote36(fichier, targetParentId = null)

        assertEquals(
            "Une image réduite dans une note doit se retrouver réduite après restauration",
            0.45f,
            relus.single().blocks.single().image!!.scale,
            0.001f
        )
    }

    @Test
    fun `une largeur aberrante est ramenee dans les bornes a l'affichage`() {
        // Un `.36note` bricolé à la main ne doit pas produire une image de trois pixels, ni un
        // fichier refusé : on borne à l'usage, pas à la lecture.
        // 1.22 : c'est la largeur du téléphone (fraction de l'écran) qui est bornée.
        val image = ImageRef(id = "a", key = "b", width = 400, height = 300)
        // Densité 0,5 : taille d'origine de 800 dp, au-delà de l'écran de 500 dp.
        assertEquals(800f, image.copy(largeurTelephone = 12f).largeurSurTelephone(500f, 2000f, 0.5f), 0.001f)
        assertEquals(75f, image.copy(largeurTelephone = 0.01f).largeurSurTelephone(500f, 2000f, 0.5f), 0.001f)
        assertEquals(500f, image.largeurSurTelephone(500f, 2000f, 0.5f), 0.001f)
    }

    // ---------------------------------------------------------------- ménage

    @Test
    fun `supprimer une note efface les fichiers de ses images`() {
        val reference = poserImage("a-effacer")
        val note = Item(
            type = ItemType.NOTE,
            title = "Éphémère",
            blocks = listOf(Block(id = "b", type = BlockType.IMAGE, image = reference)),
            imageIds = listOf(reference.id)
        )
        app.repository.upsert(note)
        assertNotNull(ImageStore.lireChiffre(app, reference.id))

        // Le ménage s'appuie sur `imageIds`, pas sur les blocs : c'est ce qui le rend possible
        // même pour une note qu'on n'a pas le droit de lire.
        ImageStore.effacer(app, app.repository.find(note.id)!!.imageIds)
        assertNull(ImageStore.lireChiffre(app, reference.id))
    }

    @Test
    fun `ecrire une note tient a jour la liste de ses images`() {
        val reference = poserImage("suivie")
        val note = Item(type = ItemType.NOTE, title = "Album", blocks = listOf(Block(id = "t", text = "")))
        app.repository.upsert(note)

        app.access.stageBlocks(
            note.id,
            listOf(Block(id = "i", type = BlockType.IMAGE, image = reference))
        )
        assertEquals(listOf(reference.id), app.repository.find(note.id)!!.imageIds)

        // Et la liste se vide quand l'image est retirée.
        app.access.stageBlocks(note.id, listOf(Block(id = "t", text = "plus d'image")))
        assertTrue(app.repository.find(note.id)!!.imageIds.isEmpty())
    }

    // ---------------------------------------------------------------- exports texte

    @Test
    fun `les exports texte signalent l'image sans pretendre la transporter`() {
        val blocs = listOf(Block(id = "i", type = BlockType.IMAGE, text = "la plage"))

        val markdown = Exporter.blocksToMarkdown(blocs)
        assertTrue(markdown.contains("la plage"))
        assertFalse(
            "Un lien vers un fichier absent donnerait une image cassée chez le lecteur",
            markdown.contains("](")
        )
        assertTrue(Exporter.blocksToKeepText(blocs).contains("la plage"))
    }
}
