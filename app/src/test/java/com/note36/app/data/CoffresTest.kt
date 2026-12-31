package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

/**
 * Règle unique des coffres (D-028), vérifiée seule : le chiffrement est remplacé par une
 * étiquette lisible, pour voir exactement ce qui a été chiffré et avec quelle clé.
 */
// Robolectric : la vérification réelle par AES-GCM passe par android.util.Base64 (Crypto).
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class CoffresTest {

    private val verrou = LockInfo(salt = "sel", check = "jeton")
    private val autreVerrou = LockInfo(salt = "autre-sel", check = "autre-jeton")
    private val cleCoffre: SecretKey = SecretKeySpec(ByteArray(32) { 1 }, "AES")

    private val coffre = Item(id = "coffre", type = ItemType.FOLDER, title = "Coffre", lock = verrou, lockOwnerId = "coffre")
    private val secrete = Item(id = "secrete", parentId = "coffre", title = "Secret", lockOwnerId = "coffre", encrypted = "chiffre")
    private val libre = Item(id = "libre", title = "Libre", blocks = listOf(Block(id = "b", text = "public")))
    private val base = listOf(coffre, secrete, libre)

    private fun chiffrer(cle: SecretKey, blocs: List<Block>) =
        "chiffre(${cle.encoded.first()}):" + blocs.joinToString("|") { it.text }

    private fun verifier(
        final: List<Item>,
        ecrits: Set<String>,
        retires: Set<String> = emptySet(),
        ouvert: Boolean = true,
        avant: List<Item> = base,
    ) = Coffres.verifier(
        final, ecrits, avant.associateBy { it.id }, retires,
        cle = { id -> cleCoffre.takeIf { ouvert && id == "coffre" } },
        chiffrer = ::chiffrer,
        dechiffrable = { cle, charge -> charge == "chiffre" || charge.startsWith("chiffre(${cle.encoded.first()}):") },
    )

    @Test
    fun `un contenu arrive chiffre pour une autre cle est refuse coffre ouvert`() {
        val etrangere = secrete.copy(encrypted = "chiffre(9):autre clé")
        val final = base.map { if (it.id == "secrete") etrangere else it }
        val verdict = verifier(final, setOf("secrete")) as Coffres.Refus
        assertFalse(verdict.ferme)
        assertEquals(listOf("secrete"), verdict.elements)
        assertEquals(setOf("coffre"), verdict.porteurs)
    }

    @Test
    fun `un contenu arrive chiffre pour la bonne cle est admis, coffre ferme admis tel quel`() {
        val bonne = secrete.copy(encrypted = "chiffre(1):bonne clé")
        val final = base.map { if (it.id == "secrete") bonne else it }
        assertTrue(verifier(final, setOf("secrete")) is Coffres.Conforme)
        val etrangere = base.map { if (it.id == "secrete") secrete.copy(encrypted = "chiffre(9):x") else it }
        assertTrue(verifier(etrangere, setOf("secrete"), ouvert = false) is Coffres.Conforme)
    }

    @Test
    fun `verification reelle par AES-GCM avec la cle du porteur`() {
        val charge = Crypto.encrypt(cleCoffre, "[]")
        val arrivee = secrete.copy(encrypted = charge)
        val final = base.map { if (it.id == "secrete") arrivee else it }
        val reel = { ouvert: Boolean ->
            Coffres.verifier(
                final, setOf("secrete"), base.associateBy { it.id },
                cle = { id -> cleCoffre.takeIf { ouvert && id == "coffre" } },
                chiffrer = ::chiffrer,
            )
        }
        assertTrue(reel(true) is Coffres.Conforme)
        val autreCle: SecretKey = SecretKeySpec(ByteArray(32) { 7 }, "AES")
        val faussee = secrete.copy(encrypted = Crypto.encrypt(autreCle, "[]"))
        val refus = Coffres.verifier(
            base.map { if (it.id == "secrete") faussee else it }, setOf("secrete"), base.associateBy { it.id },
            cle = { id -> cleCoffre.takeIf { id == "coffre" } },
            chiffrer = ::chiffrer,
        )
        assertTrue(refus is Coffres.Refus)
    }

    @Test
    fun `une note en clair entree dans un coffre ouvert y est chiffree`() {
        val intruse = Item(id = "intruse", parentId = "coffre", title = "Intruse", blocks = listOf(Block(id = "b", text = "en clair")))
        val verdict = verifier(base + intruse, setOf("intruse")) as Coffres.Conforme
        val stockee = verdict.elements.single { it.id == "intruse" }
        assertEquals("coffre", stockee.lockOwnerId)
        assertTrue(stockee.blocks.isEmpty())
        assertEquals("chiffre(1):en clair", stockee.encrypted)
        assertEquals(setOf("intruse"), verdict.chiffres)
    }

    @Test
    fun `une note en clair entree dans un coffre ferme refuse toute l operation`() {
        val intruse = Item(id = "intruse", parentId = "coffre", title = "Intruse", blocks = listOf(Block(id = "b", text = "en clair")))
        val autre = libre.copy(title = "Renommée")
        val verdict = verifier(base.map { if (it.id == "libre") autre else it } + intruse, setOf("intruse", "libre"), ouvert = false)
        verdict as Coffres.Refus
        assertTrue(verdict.ferme)
        assertEquals(listOf("intruse"), verdict.elements)
        assertEquals(setOf("coffre"), verdict.porteurs)
    }

    @Test
    fun `un sous-dossier en clair est rattache au coffre ouvert, refuse s il est ferme`() {
        val sous = Item(id = "sous", parentId = "coffre", type = ItemType.FOLDER, title = "Sous")
        val ouvert = verifier(base + sous, setOf("sous")) as Coffres.Conforme
        assertEquals("coffre", ouvert.elements.single { it.id == "sous" }.lockOwnerId)
        assertNull(ouvert.elements.single { it.id == "sous" }.encrypted)
        assertTrue((verifier(base + sous, setOf("sous"), ouvert = false) as Coffres.Refus).ferme)
    }

    @Test
    fun `un dossier deplace dans un coffre ouvert y fait chiffrer son contenu`() {
        val dossier = Item(id = "dossier", type = ItemType.FOLDER, title = "Dossier")
        val note = Item(id = "note", parentId = "dossier", title = "Note", blocks = listOf(Block(id = "b", text = "texte")))
        val avant = base + dossier + note
        val final = base + dossier.copy(parentId = "coffre") + note
        val verdict = verifier(final, setOf("dossier"), avant = avant) as Coffres.Conforme
        assertEquals(setOf("dossier", "note"), verdict.chiffres)
        assertEquals("chiffre(1):texte", verdict.elements.single { it.id == "note" }.encrypted)
    }

    @Test
    fun `retirer ou changer un verrou exige de reecrire tout ce qui le designe`() {
        val sansVerrou = coffre.copy(lock = null, lockOwnerId = null)
        val partiel = verifier(listOf(sansVerrou, secrete, libre), setOf("coffre"))
        partiel as Coffres.Refus
        assertFalse(partiel.ferme)
        assertEquals(listOf("secrete"), partiel.elements)

        val enClair = secrete.copy(lockOwnerId = null, encrypted = null, blocks = listOf(Block(id = "b", text = "levé")))
        assertTrue(verifier(listOf(sansVerrou, enClair, libre), setOf("coffre", "secrete")) is Coffres.Conforme)

        val change = coffre.copy(lock = autreVerrou)
        assertTrue(verifier(listOf(change, secrete, libre), setOf("coffre")) is Coffres.Refus)
    }

    @Test
    fun `changer un mot de passe ne demande pas de reecrire un sous-dossier, il n'a rien de chiffre`() {
        val sous = Item(id = "sous", parentId = "coffre", type = ItemType.FOLDER, title = "Sous-dossier", lockOwnerId = "coffre")
        val change = coffre.copy(lock = autreVerrou)
        val rechiffree = secrete.copy(encrypted = "chiffre avec le nouveau")
        val verdict = verifier(
            listOf(change, sous, rechiffree, libre), setOf("coffre", "secrete"), ouvert = false,
            avant = listOf(coffre, sous, secrete, libre)
        )
        assertTrue("Le PC n'envoie pas un dossier qui n'a pas changé : $verdict", verdict is Coffres.Conforme)
    }

    @Test
    fun `une cle ouverte dont le verrou change ne verifie ni ne chiffre plus rien`() {
        val neuf = coffre.copy(lock = autreVerrou)
        // Tout le contenu réécrit avec la nouvelle clé : l'ancienne ne peut pas le juger.
        val rechiffree = secrete.copy(encrypted = "chiffre(9):nouvelle clé")
        assertTrue(verifier(listOf(neuf, rechiffree, libre), setOf("coffre", "secrete")) is Coffres.Conforme)
        // Une note en clair qui entre en même temps serait chiffrée avec l'ancienne clé, donc perdue.
        val entree = libre.copy(parentId = "coffre")
        val refus = verifier(listOf(neuf, rechiffree, entree), setOf("coffre", "secrete", "libre"))
        assertTrue("$refus", refus is Coffres.Refus && refus.ferme)
    }

    @Test
    fun `changer un reglage du verrou sans son mot de passe ne demande pas de tout reecrire`() {
        listOf(verrou.copy(biometric = "enveloppe"), verrou.copy(autoRelock = true)).forEach { regle ->
            val verdict = verifier(base.map { if (it.id == "coffre") coffre.copy(lock = regle) else it }, setOf("coffre"))
            assertTrue("$verdict", verdict is Coffres.Conforme)
        }
    }

    @Test
    fun `une note protegee sortie de son coffre est refusee`() {
        val dehors = secrete.copy(parentId = null)
        val verdict = verifier(listOf(coffre, dehors, libre), setOf("secrete"))
        assertTrue(verdict is Coffres.Refus && !verdict.ferme)
    }

    @Test
    fun `un contenu chiffre par un autre porteur ne se repare pas`() {
        val etrangere = Item(id = "etrangere", parentId = "coffre", title = "Étrangère", lockOwnerId = "ailleurs", encrypted = "x")
        val verdict = verifier(base + etrangere, setOf("etrangere"))
        assertTrue(verdict is Coffres.Refus && !verdict.ferme)
        // Chiffrée sans porteur du tout : illisible pour toujours, refusée aussi.
        val orpheline = Item(id = "orpheline", title = "Orpheline", encrypted = "x")
        assertTrue(verifier(base + orpheline, setOf("orpheline")) is Coffres.Refus)
    }

    @Test
    fun `une note portant son propre verrou dans un coffre reste son propre porteur`() {
        val propre = Item(id = "propre", parentId = "coffre", title = "Propre", lock = autreVerrou, lockOwnerId = "propre", encrypted = "y")
        val verdict = verifier(base + propre, setOf("propre"))
        assertTrue(verdict is Coffres.Conforme && verdict.chiffres.isEmpty())
    }

    @Test
    fun `un defaut ancien que l operation ne touche pas ne la bloque pas`() {
        val ancienne = Item(id = "ancienne", parentId = "coffre", title = "Ancienne", blocks = listOf(Block(id = "b", text = "héritée")))
        val avant = base + ancienne
        val final = avant.map { if (it.id == "libre") it.copy(title = "Renommée") else it }
        val verdict = verifier(final, setOf("libre"), ouvert = false, avant = avant)
        assertTrue(verdict is Coffres.Conforme && verdict.chiffres.isEmpty())
    }

    /** L'écran et la synchronisation ouvrent et ferment en même temps, chacun de son côté. */
    @Test
    fun `un dossier referme ne redevient pas ouvert quand un autre s'ouvre au meme moment`() {
        val acces = NoteAccess(ApplicationProvider.getApplicationContext<Note36App>().repository)
        val fil = java.util.concurrent.Executors.newSingleThreadExecutor()
        try {
            repeat(4_000) { tour ->
                acces.open("a", cleCoffre)
                val depart = java.util.concurrent.CyclicBarrier(2)
                val autre = fil.submit { depart.await(); acces.open("b", cleCoffre); acces.close("b") }
                depart.await()
                acces.closeAll()
                autre.get()
                assertTrue("tour $tour : ${acces.unlockedIds}", acces.unlockedIds.isEmpty())
            }
        } finally {
            fil.shutdownNow()
        }
    }
}
