package com.note36.app.ui

import android.app.AlarmManager
import android.content.Context
import android.os.Looper
import android.view.WindowManager
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ApplicationProvider
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.CopieTableau
import com.note36.app.data.NoteAccess
import com.note36.app.data.TableData
import com.note36.app.util.AppForeground
import com.note36.app.util.ExpiryNotifier
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Runnable
import kotlinx.coroutines.async
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * Les dossiers protégés vus de l'écran : ce qui est fermé doit se voir fermé, ce qui est illisible
 * ne doit jamais être remplacé, et ce qui sort d'une protection ne doit pas sortir en clair d'une
 * autre. Notes inventées.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class CoffresEcranTest {

    private val fil: TestDispatcher = StandardTestDispatcher()
    private lateinit var app: Note36App
    private lateinit var viewModel: NotesViewModel

    @Before
    fun setUp() {
        Dispatchers.setMain(fil)
        app = ApplicationProvider.getApplicationContext()
        viewModel = NotesViewModel(app).apply { computeDispatcher = fil }
    }

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun ecrire(note: String, texte: String) =
        viewModel.updateBlocks(note, listOf(Block(type = BlockType.TEXT, text = texte)))

    private fun texte(note: String) = viewModel.blocksOf(viewModel.find(note)!!)?.joinToString { it.text }

    /** Un dossier protégé ouvert, et une note dedans. */
    private fun coffre(contenu: String): Pair<String, String> {
        val dossier = viewModel.createFolder(null, "Coffre")!!
        assertTrue(viewModel.poserMotDePasse(dossier, "essai"))
        val note = viewModel.createNote(dossier, "Note")!!
        ecrire(note, contenu)
        viewModel.closeNote()
        return dossier to note
    }

    // ------------------------------------------------------------ fermé hors de l'écran

    @Test
    fun `un coffre referme par le pont web se voit ferme a l'ecran`() {
        val (dossier, note) = coffre("confiture")
        fil.scheduler.advanceUntilIdle()

        app.access.closeAll() // ce que fait le service quand le pont s'éteint
        fil.scheduler.advanceUntilIdle()

        assertTrue("La note paraît ouverte, et vide", viewModel.isLocked(viewModel.find(note)!!))
        assertTrue(viewModel.ouvrirCoffre(dossier, "essai"))
        assertEquals("confiture", texte(note))
    }

    @Test
    fun `quitter l'application apres une fermeture par le pont met l'ecran d'accord`() {
        val (_, note) = coffre("confiture")
        app.access.closeAll()
        viewModel.relockAll()
        assertTrue(viewModel.isLocked(viewModel.find(note)!!))
    }

    /** Lance le calcul, quitte l'application avant sa fin, puis le laisse finir. */
    private fun <T> enQuittantPendant(calcul: suspend () -> T): T {
        val attente = Attente()
        viewModel.computeDispatcher = attente
        val resultat = CoroutineScope(fil).async { calcul() }
        fil.scheduler.runCurrent()
        viewModel.relockAll()
        attente.finir()
        fil.scheduler.advanceUntilIdle()
        return resultat.getCompleted()
    }

    @Test
    fun `quitter l'application pendant le calcul du mot de passe ne laisse rien d'ouvert`() {
        val (dossier, note) = coffre("confiture")
        viewModel.relockAll()

        assertNull(enQuittantPendant { viewModel.unlock(dossier, "essai") })

        assertTrue("Le coffre s'est ouvert après la sortie", viewModel.isLocked(viewModel.find(note)!!))
        assertFalse(app.access.hasKey(dossier))
    }

    @Test
    fun `quitter l'application pendant la pose du mot de passe protege et referme`() {
        val note = viewModel.createNote(null, "Banque")!!
        ecrire(note, "confiture")
        viewModel.closeNote()

        assertTrue(enQuittantPendant { viewModel.setLock(note, "essai") })

        val protegee = viewModel.find(note)!!
        assertTrue(protegee.blocks.isEmpty() && protegee.encrypted != null)
        assertTrue("La note est restée ouverte", viewModel.isLocked(protegee))
        assertTrue(viewModel.ouvrirCoffre(note, "essai"))
        assertEquals("confiture", texte(note))
    }

    /** Un calcul qui dure : il ne commence que lorsque l'essai le décide. */
    private class Attente : CoroutineDispatcher() {
        private val file = ArrayDeque<Runnable>()
        override fun dispatch(context: CoroutineContext, block: Runnable) { file.addLast(block) }
        fun finir() { while (file.isNotEmpty()) file.removeFirst().run() }
    }

    // ------------------------------------------------------------ une protection dans une autre

    @Test
    fun `retirer le mot de passe d'une note rangee dans un dossier protege la laisse chiffree`() {
        val dossier = viewModel.createFolder(null, "Coffre")!!
        val note = viewModel.createNote(dossier, "Note")!!
        ecrire(note, "confiture")
        assertTrue(viewModel.poserMotDePasse(note, "à elle"))
        assertTrue(viewModel.poserMotDePasse(dossier, "du dossier"))

        assertTrue(viewModel.removeLock(note))

        val rangee = viewModel.find(note)!!
        assertNull(rangee.lock)
        assertEquals(dossier, rangee.lockOwnerId)
        assertNotNull("La note est en clair dans un dossier protégé", rangee.encrypted)
        assertTrue(rangee.blocks.isEmpty())
        assertEquals("confiture", texte(note))
    }

    @Test
    fun `une note protegee par son dossier renvoie a ce dossier pour retirer la protection`() {
        val dossier = viewModel.createFolder(null, "Banque")!!
        val note = viewModel.createNote(dossier, "Liste de courses")!!
        val sous = viewModel.createFolder(dossier, "Comptes")!!
        assertNull(viewModel.protegePar(viewModel.find(note)!!))
        assertTrue(viewModel.poserMotDePasse(dossier, "du dossier"))

        assertEquals(dossier, viewModel.protegePar(viewModel.find(note)!!)?.id)
        assertEquals(dossier, viewModel.protegePar(viewModel.find(sous)!!)?.id)
        assertNull("Le dossier a la sienne", viewModel.protegePar(viewModel.find(dossier)!!))
        // Le mot de passe d'une note lui reste propre, même dans un dossier.
        val seule = viewModel.createNote(null, "Seule")!!
        assertTrue(viewModel.poserMotDePasse(seule, "à elle"))
        assertNull(viewModel.protegePar(viewModel.find(seule)!!))
    }

    @Test
    fun `dossier protege ferme, le mot de passe d'une note dedans ne se retire pas`() {
        val dossier = viewModel.createFolder(null, "Coffre")!!
        val note = viewModel.createNote(dossier, "Note")!!
        ecrire(note, "confiture")
        viewModel.poserMotDePasse(note, "à elle")
        viewModel.poserMotDePasse(dossier, "du dossier")
        viewModel.relock(dossier)

        assertFalse(viewModel.removeLock(note))
        assertEquals("confiture", texte(note))
        assertNotNull(viewModel.find(note)!!.encrypted)
    }

    @Test
    fun `retrait refuse, la raison dit quoi ouvrir`() {
        val dossier = viewModel.createFolder(null, "Coffre")!!
        val note = viewModel.createNote(dossier, "Note")!!
        ecrire(note, "confiture")
        viewModel.poserMotDePasse(note, "à elle")
        viewModel.poserMotDePasse(dossier, "du dossier")
        viewModel.relock(dossier)
        assertTrue(viewModel.raisonDuRefus(note), viewModel.raisonDuRefus(note).contains("« Coffre »"))
        viewModel.relock(note)
        assertTrue(viewModel.raisonDuRefus(note).startsWith("Déverrouillez d'abord"))
        viewModel.ouvrirCoffre(dossier, "du dossier")
        viewModel.ouvrirCoffre(note, "à elle")
        rendreIllisible(note)
        assertTrue(viewModel.raisonDuRefus(note), viewModel.raisonDuRefus(note).contains("ne sait pas lire"))
    }

    @Test
    fun `fermer un coffre pendant qu'un autre fil enregistre ne perd pas la derniere frappe`() {
        val (dossier, note) = coffre("confiture")
        fil.scheduler.advanceUntilIdle()
        app.access.stageBlocks(note, listOf(Block(type = BlockType.TEXT, text = "confiture de figues")))

        val occupe = java.util.concurrent.CountDownLatch(1)
        val libere = java.util.concurrent.CountDownLatch(1)
        // Le dépôt est pris, un autre fil (pont web, sauvegarde) commence à enregistrer, et on ferme.
        val pris = kotlin.concurrent.thread { app.repository.updateSi { occupe.countDown(); libere.await(); null } }
        occupe.await()
        val enregistre = kotlin.concurrent.thread { app.access.flushPendingEncrypt() }
        while (enregistre.state != Thread.State.BLOCKED && enregistre.isAlive) Thread.sleep(5)
        val ferme = kotlin.concurrent.thread { app.access.close(dossier) }
        while (ferme.state != Thread.State.BLOCKED && ferme.isAlive) Thread.sleep(5)
        libere.countDown()
        listOf(pris, enregistre, ferme).forEach { it.join(5_000) }

        assertTrue(viewModel.ouvrirCoffre(dossier, "essai"))
        assertEquals("confiture de figues", texte(note))
    }

    @Test
    fun `fermer un coffre n'oublie pas des cellules copiees d'une note libre`() {
        val (dossier, _) = coffre("confiture")
        CopieTableau.retenir(TableData(), protegee = false)
        app.access.close(dossier)
        assertNotNull(CopieTableau.derniereCopie)

        viewModel.ouvrirCoffre(dossier, "essai")
        CopieTableau.retenir(TableData(), protegee = true)
        app.access.closeAll()
        assertNull("Cellules d'une note protégée gardées après sa fermeture", CopieTableau.derniereCopie)
    }

    // ------------------------------------------------------------ contenu illisible

    /** Une note qu'une version plus récente aurait écrite : bonne clé, contenu inconnu ici. */
    private fun rendreIllisible(note: String): String {
        val abime = "contenu-que-cette-version-ne-lit-pas"
        app.access.forgetContent(listOf(note))
        app.repository.updateItem(note) { it.copy(encrypted = abime) }
        return abime
    }

    @Test
    fun `ecrire dans une note illisible ne la remplace pas`() {
        val (_, note) = coffre("confiture")
        val abime = rendreIllisible(note)
        ecrire(note, "x")
        viewModel.closeNote()
        app.access.flushPendingEncrypt()
        assertEquals(abime, viewModel.find(note)!!.encrypted)
    }

    @Test
    fun `retirer la protection d'un dossier qui contient une note illisible ne l'efface pas`() {
        val (dossier, note) = coffre("confiture")
        val abime = rendreIllisible(note)
        assertFalse(viewModel.removeLock(dossier))
        assertEquals(abime, viewModel.find(note)!!.encrypted)
    }

    @Test
    fun `sortir une note illisible de son dossier protege ne l'efface pas`() {
        val (_, note) = coffre("confiture")
        val abime = rendreIllisible(note)
        assertNotEquals(MoveResult.OK, viewModel.moveItem(note, null))
        assertEquals(abime, viewModel.find(note)!!.encrypted)
    }

    // ------------------------------------------------------------ deux écritures à la fois

    @Test
    fun `une note ecrite pendant que son dossier se protege finit chiffree`() {
        val dossier = viewModel.createFolder(null, "Coffre")!!
        val notes = List(300) { viewModel.createNote(dossier, "Note $it")!! }
        val derniere = notes.last()
        val fini = java.util.concurrent.atomic.AtomicBoolean(false)
        val pont = kotlin.concurrent.thread {
            while (!fini.get()) app.access.stageBlocks(derniere, listOf(Block(type = BlockType.TEXT, text = "du PC")))
        }
        assertTrue(viewModel.poserMotDePasse(dossier, "essai"))
        fini.set(true)
        pont.join()
        app.access.flushPendingEncrypt()

        assertNotNull("Note en clair dans un dossier protégé", viewModel.find(derniere)!!.encrypted)
        assertEquals("du PC", texte(derniere))
    }

    // ------------------------------------------------------------ dossier disparu

    @Test
    fun `une note creee dans un dossier disparu va a la racine`() {
        val dossier = viewModel.createFolder(null, "Éphémère")!!
        viewModel.openFolder(dossier)
        app.repository.delete(dossier) // supprimé depuis le PC, ou arrivé à échéance

        val note = viewModel.createNote(viewModel.currentFolderId, "Perdue ?")!!

        assertNull("Rangée dans un dossier qui n'existe plus", viewModel.find(note)!!.parentId)
    }

    @Test
    fun `une note dont le dossier a disparu se retrouve a l'accueil`() {
        val dossier = viewModel.createFolder(null, "Éphémère")!!
        val note = viewModel.createNote(dossier, "Perdue ?")!!
        app.repository.update { list -> list.filter { it.id != dossier } } // comme l'écrivaient les versions d'avant
        assertEquals(listOf(note), viewModel.contenu(null, app.repository.items.value).map { it.id })
    }

    // ------------------------------------------------------------ hors de l'application

    @Test
    fun `le rappel d'une note protegee ne montre pas son titre`() {
        val dossier = viewModel.createFolder(null, "Coffre")!!
        viewModel.poserMotDePasse(dossier, "essai")
        viewModel.createNote(dossier, "Cadeau surprise", expiresAt = System.currentTimeMillis() + 86_400_000)
        ExpiryNotifier.reschedule(app, app.repository.items.value, enabled = true)

        val alarmes = shadowOf(app.getSystemService(Context.ALARM_SERVICE) as AlarmManager).scheduledAlarms
        assertTrue(alarmes.isNotEmpty())
        val textes = alarmes.mapNotNull { it.operation }.flatMap { intention ->
            val extras = shadowOf(intention).savedIntent.extras
            extras?.keySet().orEmpty().map { extras!!.get(it).toString() }
        }
        assertTrue("Titre protégé dans une notification : $textes", textes.none { "surprise" in it })
    }
}

/** Ce que l'écran principal laisse derrière lui quand on le quitte. */
@RunWith(RobolectricTestRunner::class)
class SortieDeLApplicationTest {

    /**
     * Compose garde pour toute la machine Java l'idée qu'un rendu est déjà en file : un message
     * jeté avec l'écran laisserait les essais suivants attendre sans fin.
     */
    @After
    fun viderLaFile() = shadowOf(Looper.getMainLooper()).idle()

    /**
     * Ouvre un dossier protégé par le modèle de l'écran, et rend ce qui garde ses clés. Ce modèle retient
     * la première application créée dans la machine Java : celle d'un essai précédent, parfois.
     */
    private fun coffreOuvert(ecran: MainActivity): NoteAccess {
        val viewModel = ViewModelProvider(ecran)[NotesViewModel::class.java]
        val dossier = viewModel.createFolder(null, "Coffre")!!
        viewModel.poserMotDePasse(dossier, "essai")
        shadowOf(Looper.getMainLooper()).idle()
        val acces = viewModel.getApplication<Note36App>().access
        assertFalse(acces.unlockedIds.isEmpty())
        return acces
    }

    @Test
    @Config(sdk = [33])
    fun `partage annule, la sortie suivante referme quand meme`() {
        val ecran = org.robolectric.Robolectric.buildActivity(MainActivity::class.java).setup()
        val acces = coffreOuvert(ecran.get())

        // Le menu de partage ne couvre pas tout l'écran : l'application est en pause, pas arrêtée.
        AppForeground.expectExternalActivity()
        ecran.pause().resume()
        ecran.pause().stop()

        assertTrue("Le coffre est resté ouvert", acces.unlockedIds.isEmpty())
    }

    @Test
    @Config(sdk = [30])
    fun `coffre ouvert, l'ecran ne part pas dans les applications recentes`() {
        val ecran = org.robolectric.Robolectric.buildActivity(MainActivity::class.java).setup()
        fun protege(): Boolean {
            shadowOf(Looper.getMainLooper()).idle()
            return ecran.get().window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE != 0
        }
        assertFalse(protege())
        val acces = coffreOuvert(ecran.get())
        assertTrue("Note protégée visible dans les applications récentes", protege())
        acces.closeAll()
        assertFalse(protege())
    }
}
