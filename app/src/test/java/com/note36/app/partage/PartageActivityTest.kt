package com.note36.app.partage

import android.content.Intent
import android.os.Looper
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.test.core.app.ApplicationProvider
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Le parcours réel d'un partage reçu : intention, choix de la note, écriture. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class PartageActivityTest {

    private lateinit var app: Note36App

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
        PartageActivity.roueAnimee = false
        // Aucun accès réseau pendant les tests : l'aperçu est coupé.
        app.settings.setApercuLiens(false)
    }

    @After
    fun tearDown() {
        app.settings.setApercuLiens(true)
        // Un message d'affichage jeté avec l'écran bloquerait les essais Compose suivants.
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun note(titre: String, texte: String): Item {
        val maintenant = System.currentTimeMillis()
        val item = Item(
            type = ItemType.NOTE, title = titre, createdAt = maintenant, updatedAt = maintenant,
            blocks = listOf(Block(type = BlockType.TEXT, text = texte))
        )
        app.repository.upsert(item)
        return item
    }

    private fun partage(texte: String, sujet: String? = null) = Intent(app, PartageActivity::class.java).apply {
        action = Intent.ACTION_SEND
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, texte)
        sujet?.let { putExtra(Intent.EXTRA_SUBJECT, it) }
    }

    /** Laisse tourner le fil principal et les tâches de fond jusqu'à la fermeture de l'écran. */
    private fun attendreLaFin(activite: PartageActivity) {
        val limite = System.currentTimeMillis() + 5_000
        while (!activite.isFinishing && System.currentTimeMillis() < limite) {
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(20)
        }
    }

    @Test
    fun `une cible de partage directe ajoute a la suite sans rien effacer`() {
        val cible = note("Liens", "déjà là")
        val intention = partage("Une vidéo https://youtu.be/dQw4w9WgXcQ")
            .putExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID, RaccourcisPartage.identifiant(cible.id))

        val activite = Robolectric.buildActivity(PartageActivity::class.java, intention).setup().get()
        attendreLaFin(activite)

        assertTrue(activite.isFinishing)
        val blocs = app.access.blocksOf(app.repository.find(cible.id)!!)!!
        // Un seul paragraphe : le partage rejoint le texte existant, à la ligne.
        assertEquals(1, blocs.size)
        assertEquals("déjà là\nUne vidéo https://youtu.be/dQw4w9WgXcQ", blocs.first().text)
        // Aucune note neuve créée au passage.
        assertEquals(1, app.repository.items.value.count { it.title == "Liens" })
    }

    @Test
    fun `sans cible, l'ecran demande la note au lieu d'en creer une`() {
        val avant = app.repository.items.value.size
        val activite = Robolectric.buildActivity(PartageActivity::class.java, partage("https://exemple.fr/a"))
            .setup().get()
        shadowOf(Looper.getMainLooper()).idle()
        assertFalse(activite.isFinishing)
        assertEquals(avant, app.repository.items.value.size)
    }

    @Test
    fun `avec l'apercu propose, un lien partage pose la question avant d'ecrire`() {
        app.settings.setApercuLiens(true)
        val cible = note("Vidéos", "déjà là")
        val intention = partage("https://youtu.be/dQw4w9WgXcQ")
            .putExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID, RaccourcisPartage.identifiant(cible.id))
        val activite = Robolectric.buildActivity(PartageActivity::class.java, intention).setup().get()
        shadowOf(Looper.getMainLooper()).idle()
        // Même par une cible directe : rien n'est écrit tant que la question n'a pas de réponse.
        assertFalse(activite.isFinishing)
        assertEquals(listOf("déjà là"), app.repository.find(cible.id)!!.blocks.map { it.text })
    }

    @Test
    fun `une sauvegarde partagee en texte repart vers l'import`() {
        val activite = Robolectric.buildActivity(
            PartageActivity::class.java, partage("{\"app\":\"36Note\",\"items\":[]}")
        ).setup().get()
        assertTrue(activite.isFinishing)
        val suivante = shadowOf(activite).nextStartedActivity
        assertNotNull(suivante)
        assertEquals(MainActivity::class.java.name, suivante.component?.className)
        assertEquals(Intent.ACTION_SEND, suivante.action)
    }

    @Test
    fun `une note protegee recoit le partage avec son mot de passe, puis se referme`() {
        val (verrou, cle) = Crypto.createLock("motdepasse36")
        val cible = note("Coffre", "")
        app.repository.updateItem(cible.id) {
            it.copy(
                lock = verrou,
                lockOwnerId = cible.id,
                blocks = emptyList(),
                encrypted = app.access.encodeBlocks(cle, listOf(Block(type = BlockType.TEXT, text = "secret")))
            )
        }
        val fermee = app.repository.find(cible.id)!!
        assertTrue(app.access.isLocked(fermee))

        val activite = Robolectric.buildActivity(PartageActivity::class.java, partage("https://exemple.fr/article"))
            .setup().get()
        activite.choisir(PartageActivity.Recu("https://exemple.fr/article", null, null), fermee)
        shadowOf(Looper.getMainLooper()).idle()
        // Mauvais mot de passe : rien n'est ouvert, rien n'est écrit.
        activite.essayerMotDePasse(PartageActivity.Recu("https://exemple.fr/article", null, null), fermee, "faux")
        attendre { false }
        assertTrue(app.access.isLocked(app.repository.find(cible.id)!!))

        activite.essayerMotDePasse(PartageActivity.Recu("https://exemple.fr/article", null, null), fermee, "motdepasse36")
        attendreLaFin(activite)
        assertTrue(activite.isFinishing)

        // Le contenu est ajouté, chiffré — et la note est de nouveau fermée.
        val relue = app.repository.find(cible.id)!!
        assertTrue("la note doit être refermée après le partage", app.access.isLocked(relue))
        assertTrue(relue.blocks.isEmpty())
        val dechiffre = Crypto.decryptToString(cle, relue.encrypted!!)
        assertTrue(dechiffre, dechiffre.contains("secret") && dechiffre.contains("https://exemple.fr/article"))
    }

    @Test
    fun `quitter l'ecran sans repondre referme la note protegee`() {
        app.settings.setApercuLiens(true)
        val (verrou, cle) = Crypto.createLock("motdepasse36")
        val cible = note("Coffre", "")
        app.repository.updateItem(cible.id) {
            it.copy(
                lock = verrou, lockOwnerId = cible.id, blocks = emptyList(),
                encrypted = app.access.encodeBlocks(cle, listOf(Block(type = BlockType.TEXT, text = "secret")))
            )
        }
        val recu = PartageActivity.Recu("https://exemple.fr/article", null, null)
        val ecran = Robolectric.buildActivity(PartageActivity::class.java, partage("https://exemple.fr/article")).setup()
        ecran.get().essayerMotDePasse(recu, app.repository.find(cible.id)!!, "motdepasse36")
        attendre { !app.access.isLocked(app.repository.find(cible.id)!!) }
        assertFalse(app.access.isLocked(app.repository.find(cible.id)!!))

        ecran.pause().stop() // bouton Accueil, « Ajouter l'aperçu ? » encore affiché

        assertTrue("Le coffre est resté ouvert", app.access.isLocked(app.repository.find(cible.id)!!))
    }

    @Test
    fun `quitter pendant la preparation d'une image illisible referme aussi`() {
        val (verrou, cle) = Crypto.createLock("motdepasse36")
        val cible = note("Coffre", "")
        app.repository.updateItem(cible.id) {
            it.copy(
                lock = verrou, lockOwnerId = cible.id, blocks = emptyList(),
                encrypted = app.access.encodeBlocks(cle, listOf(Block(type = BlockType.TEXT, text = "secret")))
            )
        }
        val recu = PartageActivity.Recu(null, null, android.net.Uri.parse("content://absente/image"))
        val ecran = Robolectric.buildActivity(PartageActivity::class.java, partage("x")).setup()
        ecran.get().essayerMotDePasse(recu, app.repository.find(cible.id)!!, "motdepasse36")
        attendre { ecran.get().enCours }
        assertFalse(app.access.isLocked(app.repository.find(cible.id)!!))

        ecran.pause().stop()
        attendre { !ecran.get().enCours }

        assertTrue("Le coffre est resté ouvert", app.access.isLocked(app.repository.find(cible.id)!!))
    }

    /** Laisse tourner le fil principal un instant (la vérification du mot de passe est en tâche de fond). */
    private fun attendre(condition: () -> Boolean) {
        val limite = System.currentTimeMillis() + 3_000
        while (!condition() && System.currentTimeMillis() < limite) {
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(20)
        }
    }

    @Test
    fun `une note protegee n'est jamais une cible directe`() {
        val cible = note("Secret", "x")
        app.repository.updateItem(cible.id) { it.copy(lockOwnerId = "coffre-ferme") }
        val activite = Robolectric.buildActivity(
            PartageActivity::class.java,
            partage("https://exemple.fr").putExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID, RaccourcisPartage.identifiant(cible.id))
        ).setup().get()
        shadowOf(Looper.getMainLooper()).idle()
        // Verrouillée : l'écran de choix reste affiché, rien n'est écrit.
        assertFalse(activite.isFinishing)
        assertEquals(listOf("x"), app.repository.find(cible.id)!!.blocks.map { it.text })
    }
}
