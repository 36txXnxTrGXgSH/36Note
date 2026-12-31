package com.note36.app.data

import android.graphics.Bitmap
import android.graphics.Color
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * L'enregistrement des notes quand quelque chose va mal : fichier abîmé, téléphone plein, écriture
 * coupée en route. Dans tous les cas, ce qui était sur le téléphone doit y rester. Notes inventées.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class EnregistrementTest {

    private val app: Note36App = ApplicationProvider.getApplicationContext()
    private val principal = File(app.filesDir, "36note.json")
    private val secours = File(app.filesDir, "36note.json.bak")

    private fun note(titre: String, images: List<String> = emptyList(), expire: Long? = null) = Item(
        type = ItemType.NOTE, title = titre, createdAt = 1, updatedAt = 1, imageIds = images, expiresAt = expire
    )

    private fun document(vararg titres: String) =
        app.repository.json.encodeToString(Note36Document.serializer(), Note36Document(items = titres.map { note(it) }))

    /** L'écriture part sur un autre fil : on l'attend, cinq secondes au plus. */
    private fun attendre(condition: () -> Boolean): Boolean {
        repeat(100) { if (condition()) return true; Thread.sleep(50) }
        return condition()
    }

    private fun NotesRepository.ajouter(titre: String) {
        upsert(note(titre))
        flush()
        assertTrue("« $titre » jamais écrite", attendre { principal.isFile && principal.readText().contains(titre) })
    }

    private fun fichiers() = app.filesDir.listFiles()!!.filter { it.isFile }

    // ------------------------------------------------------------ fichier abîmé

    @Test
    fun `deux fichiers abimes, leur contenu reste sur le telephone`() {
        val coupe = document("Recette de grand-mère").dropLast(3)
        principal.writeText(coupe)
        secours.writeText(coupe)

        val repo = NotesRepository(app)
        assertTrue(repo.items.value.isEmpty())
        repo.ajouter("Première")
        repo.ajouter("Deuxième")

        assertTrue(
            "Le fichier abîmé, encore récupérable, a été effacé",
            fichiers().any { it.readText().contains("Recette de grand-mère") }
        )
    }

    @Test
    fun `fichier principal abime, la bonne copie de secours n'est pas ecrasee`() {
        val bonne = document("Ancienne")
        principal.writeText(bonne.dropLast(3))
        secours.writeText(bonne)

        val repo = NotesRepository(app)
        assertEquals(listOf("Ancienne"), repo.items.value.map { it.title })
        repo.ajouter("Nouvelle")

        assertEquals("La copie de secours a été remplacée par le fichier abîmé", bonne, secours.readText())
    }

    /** Le PC supprime chez lui ce qui manque sur un téléphone qu'il connaît : ici, rien n'a été supprimé. */
    @Test
    fun `notes reprises de la copie de secours, le PC ne reconnait plus ce telephone`() {
        val connu = app.settings.identifiantAppareil()
        app.onCreate()
        assertEquals("Un démarrage ordinaire garde l'identifiant", connu, app.settings.identifiantAppareil())

        secours.writeText(document("Ancienne"))
        principal.writeText(document("Ancienne", "Récente").dropLast(3))
        app.onCreate()

        assertEquals(listOf("Ancienne"), app.repository.items.value.map { it.title })
        assertNotEquals(connu, app.settings.identifiantAppareil())
    }

    /** La copie de secours garde l'état d'avant : celui où la note qu'on vient de protéger se lisait. */
    @Test
    fun `note protegee, son texte quitte aussi la copie de secours`() {
        val repo = NotesRepository(app)
        val note = Item(type = ItemType.NOTE, title = "Banque", createdAt = 1, updatedAt = 1, blocks = listOf(Block(text = "code 4521")))
        repo.upsert(note)
        repo.ecrireMaintenant()
        repo.ajouter("Une autre")
        assertTrue(secours.readText().contains("4521"))

        // 36Note rouvert entre-temps : la note en clair vient du fichier.
        val rouvert = NotesRepository(app)
        val cle = Crypto.deriveKey("essai", Crypto.newSalt(), 1_000)
        rouvert.updateItem(note.id) {
            it.copy(blocks = emptyList(), encrypted = NoteAccess(rouvert).encodeBlocks(cle, it.blocks), lockOwnerId = it.id)
        }
        rouvert.ecrireMaintenant()

        assertEquals(emptyList<String>(), fichiers().filter { it.readText().contains("4521") }.map { it.name })
        assertEquals(2, repo.json.decodeFromString(Note36Document.serializer(), secours.readText()).items.size)
    }

    @Test
    fun `tout supprimer efface aussi les fichiers mis de cote`() {
        principal.writeText(document("Privée").dropLast(3))
        val repo = NotesRepository(app)
        repo.wipe()
        assertTrue("Un texte de note est resté", attendre { fichiers().none { it.readText().contains("Privée") } })
    }

    // ------------------------------------------------------------ téléphone plein

    /** Un dossier non vide à la place du fichier : aucune écriture ne peut aboutir. */
    private fun occuper(): File {
        principal.mkdirs()
        return File(principal, "occupe").apply { writeText("x") }
    }

    @Test
    fun `ecriture impossible, l'echec se voit et l'enregistrement reprend tout seul`() {
        val repo = NotesRepository(app, delaiReessaiMs = 200)
        val gene = occuper()
        repo.upsert(note("Essai"))
        assertFalse(repo.ecrireMaintenant())
        assertTrue(repo.echecEcriture.value)

        gene.delete()
        principal.delete()

        assertTrue("Rien n'a réessayé", attendre { !repo.echecEcriture.value })
        assertTrue(principal.readText().contains("Essai"))
    }

    /** Chaque synchronisation avec le PC demande l'état : tout était réécrit, même pour rien. */
    @Test
    fun `rien de neuf, le fichier n'est pas reecrit`() {
        val repo = NotesRepository(app)
        repo.upsert(note("Essai"))
        assertTrue(repo.ecrireMaintenant())
        val temoin = principal.readText() + " "
        principal.writeText(temoin)

        assertTrue(repo.ecrireMaintenant())
        assertEquals("Réécrit sans changement", temoin, principal.readText())

        repo.upsert(note("Autre"))
        assertTrue(repo.ecrireMaintenant())
        assertTrue(principal.readText().contains("Autre"))

        // Rouvert : ce qui vient d'être lu est déjà dans le fichier.
        val relu = principal.readText() + " "
        principal.writeText(relu)
        val rouvert = NotesRepository(app)
        assertTrue(rouvert.ecrireMaintenant())
        assertEquals("Réécrit sans changement", relu, principal.readText())
    }

    @Test
    fun `derniere ecriture ratee ou fichier abime, on reessaie toujours`() {
        val repo = NotesRepository(app)
        val gene = occuper()
        repo.upsert(note("Essai"))
        repeat(2) { assertFalse("Jamais écrit : ne pas l'annoncer", repo.ecrireMaintenant()) }
        gene.delete()
        principal.delete()
        assertTrue(repo.ecrireMaintenant())
        assertTrue(principal.readText().contains("Essai"))

        // Repris de la copie de secours : le fichier principal, lui, ne contient pas ces notes.
        secours.deleteRecursively()
        secours.writeText(document("Ancienne"))
        principal.writeText(document("Ancienne").dropLast(3))
        val repris = NotesRepository(app)
        assertTrue(repris.ecrireMaintenant())
        assertTrue(repris.json.decodeFromString(Note36Document.serializer(), principal.readText()).items.isNotEmpty())
    }

    @Test
    fun `ecriture impossible, aucun reste de fichier`() {
        val repo = NotesRepository(app)
        occuper()
        repo.upsert(note("Essai"))
        repo.flush()
        Thread.sleep(1500)
        assertTrue(app.filesDir.listFiles()!!.none { it.name.endsWith(".tmp") })
    }

    // ------------------------------------------------------------ images

    private fun photo(): ImageRef {
        val image = Bitmap.createBitmap(40, 20, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.RED) }
        val octets = ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        return ImageStore.enregistrerOctets(app, octets)!!
    }

    /** Un second nom pour le même fichier : il montre si le fichier a été réécrit sur place. */
    @Test
    fun `pivoter une photo n'ecrit jamais par-dessus la seule copie`() {
        val photo = photo()
        val fichier = ImageStore.fichier(app, photo.id)
        val avant = fichier.readBytes()
        val temoin = File(app.filesDir, "temoin").toPath()
        Files.createLink(temoin, fichier.toPath())

        assertNotNull(ImageStore.pivoter(app, photo, 1))

        assertFalse(avant.contentEquals(fichier.readBytes()))
        assertArrayEquals("La photo a été réécrite sur place", avant, Files.readAllBytes(temoin))
    }

    @Test
    fun `image restauree a moitie, un second import la repare`() {
        val photo = photo()
        val entiere = ImageStore.lireChiffre(app, photo.id)!!
        ImageStore.fichier(app, photo.id).writeText(entiere.take(100))

        assertTrue(ImageStore.reposerChiffre(app, photo.id, entiere))

        assertNotNull("L'image reste illisible", ImageStore.lire(app, photo))
    }

    @Test
    fun `une image entiere n'est pas remplacee par une archive tronquee`() {
        val photo = photo()
        val entiere = ImageStore.lireChiffre(app, photo.id)!!
        ImageStore.reposerChiffre(app, photo.id, entiere.take(100))
        assertEquals(entiere, ImageStore.lireChiffre(app, photo.id))
    }

    @Test
    fun `les photos d'une note expiree partent avec elle, sauf si une autre note les cite`() {
        val seule = photo().id
        val partagee = photo().id
        app.repository.upsert(note("Reste", listOf(partagee)))
        app.repository.upsert(note("Expire", listOf(seule, partagee), expire = 5))

        assertEquals(1, app.repository.purgeExpired())

        assertFalse("Fichier orphelin", ImageStore.fichier(app, seule).exists())
        assertTrue(ImageStore.fichier(app, partagee).exists())
    }

    @Test
    fun `les photos d'une note supprimee depuis le PC partent avec elle`() {
        val image = photo().id
        val item = note("Du PC", listOf(image))
        app.repository.upsert(item)
        app.repository.delete(item.id, Suppressions.ORIGINE_PONT)
        assertFalse("Fichier orphelin", ImageStore.fichier(app, image).exists())
    }

    /** Au fil de l'eau : le même fichier qu'en une fois, émojis et accents compris. */
    @Test
    fun `le fichier ecrit se relit a l'identique`() {
        val texte = "Été 😀 \"guillemets\" \\ tab\t fin\n".repeat(5_000)
        app.repository.upsert(note("Longue").copy(blocks = listOf(Block(id = "b", text = texte))))
        assertTrue(app.repository.ecrireMaintenant())
        val relu = app.repository.json.decodeFromString(Note36Document.serializer(), principal.readText())
        assertEquals(app.repository.items.value, relu.items)
    }
}
