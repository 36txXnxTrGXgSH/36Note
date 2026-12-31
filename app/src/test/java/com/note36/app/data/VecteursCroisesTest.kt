package com.note36.app.data

import androidx.test.core.app.ApplicationProvider
import com.note36.app.BuildConfig
import com.note36.app.Note36App
import com.note36.app.data.exchange.Exporter
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Random
import java.util.TimeZone
import java.util.zip.CRC32
import java.util.zip.Deflater
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assume
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Vecteurs de test croisés pour 36Note Windows (fiche FR-002 du dépôt Windows).
 *
 * ⚠️ **Hors de la suite ordinaire** : ce test ne tourne que si `NOTE36_VECTEURS` désigne le
 * dossier de sortie. Il ne vérifie presque rien de neuf ; il **fabrique** des fichiers JSON avec
 * le vrai code de l'application — [Crypto], [NoteAccess.encodeBlocks], [ImageStore],
 * [Exporter] et l'objet `json` de [NotesRepository] — pour que la version Windows prouve qu'elle
 * lit et écrit les mêmes octets.
 *
 * Toutes les notes, tous les mots de passe et toutes les images sont **inventés**.
 *
 * ```
 * NOTE36_VECTEURS=build/vecteurs-36note ./gradlew :app:testDebugUnitTest --tests "*VecteursCroisesTest*" --rerun
 * ```
 * (un chemin relatif part du dossier `app/`). `--rerun` est nécessaire : Gradle ignore la
 * variable d'environnement dans son contrôle « à jour » et sauterait sinon le test déjà passé
 * sans elle. Les IV, les sels de `createLock` et les clés et identifiants d'images sont tirés au
 * hasard par le code de l'application : deux générations diffèrent, chacune est valable. Le format est décrit dans
 * `tests/vecteurs/LISEZ-MOI.md` du dépôt Windows.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class VecteursCroisesTest {

    private val dossierSortie: String? = System.getenv("NOTE36_VECTEURS")
    private lateinit var sortie: File
    private lateinit var app: Note36App
    private val repoJson get() = app.repository.json
    private val listeBlocs = ListSerializer(Block.serializer())

    /** Mise en page des fichiers de vecteurs (le contenu Android exact est rangé en chaîne). */
    private val sortieJson = Json { prettyPrint = true }

    private var fuseauAvant: TimeZone? = null

    @Before
    fun preparer() {
        Assume.assumeTrue("vecteurs non demandés", dossierSortie != null)
        sortie = File(dossierSortie!!).apply { mkdirs() }
        app = ApplicationProvider.getApplicationContext()
        fuseauAvant = TimeZone.getDefault()
        // `noteToMarkdown` formate la date dans le fuseau du téléphone : on le fixe.
        TimeZone.setDefault(TimeZone.getTimeZone(FUSEAU))
    }

    @After
    fun retablir() {
        fuseauAvant?.let { TimeZone.setDefault(it) }
    }

    // ------------------------------------------------------------------ outils

    private fun octets(graine: Long, taille: Int): ByteArray =
        ByteArray(taille).also { Random(graine).nextBytes(it) }

    private fun entete(o: JsonObjectBuilder, description: String) {
        o.put("format", 1)
        o.put("producteur", "36Note Android")
        o.put("versionAndroid", BuildConfig.VERSION_NAME)
        o.put("versionCode", BuildConfig.VERSION_CODE)
        o.put("description", description)
        o.putJsonObject("fournisseursJvm") {
            put("pbkdf2", SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").provider.name)
            put("aesGcm", Cipher.getInstance("AES/GCM/NoPadding").provider.name)
        }
    }

    private fun ecrire(nom: String, contenu: JsonObject) {
        File(sortie, nom).writeText(sortieJson.encodeToString(JsonObject.serializer(), contenu) + "\n")
    }

    private fun enJson(item: Item): JsonElement = repoJson.encodeToJsonElement(Item.serializer(), item)
    private fun enJson(lock: LockInfo): JsonElement = repoJson.encodeToJsonElement(LockInfo.serializer(), lock)
    private fun enJson(ref: ImageRef): JsonElement = repoJson.encodeToJsonElement(ImageRef.serializer(), ref)
    private fun enJson(blocs: List<Block>): JsonElement = repoJson.encodeToJsonElement(listeBlocs, blocs)

    /** Un PNG 2 × 2 en couleurs vraies, fabriqué à la main : quatre pixels inventés. */
    private fun png2x2(): ByteArray {
        fun bloc(type: String, donnees: ByteArray): ByteArray {
            val sortie = ByteArrayOutputStream()
            fun entier(v: Int) = sortie.write(byteArrayOf((v ushr 24).toByte(), (v ushr 16).toByte(), (v ushr 8).toByte(), v.toByte()))
            entier(donnees.size)
            val corps = type.toByteArray(Charsets.US_ASCII) + donnees
            sortie.write(corps)
            entier(CRC32().apply { update(corps) }.value.toInt())
            return sortie.toByteArray()
        }
        val ihdr = byteArrayOf(0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0, 0, 0) // 2 × 2, 8 bits, RVB
        // Chaque ligne : octet de filtre 0 puis deux pixels RVB.
        val brut = byteArrayOf(
            0, 0xE6.toByte(), 0x39, 0x46, 0x2A, 0x9D.toByte(), 0x8F.toByte(),
            0, 0xF4.toByte(), 0xA2.toByte(), 0x61, 0x26, 0x46, 0x53
        )
        val deflater = Deflater(9).apply { setInput(brut); finish() }
        val tampon = ByteArray(256)
        val idat = tampon.copyOf(deflater.deflate(tampon)).also { deflater.end() }
        val signature = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
        return signature + bloc("IHDR", ihdr) + bloc("IDAT", idat) + bloc("IEND", ByteArray(0))
    }

    // ------------------------------------------------------------------ chiffrement.json

    private class Cas(val nom: String, val motDePasse: String, val iterations: Int, val clair: ByteArray, val texte: Boolean)

    @Test
    fun `chiffrement - derivation de cle et charges AES-GCM`() {
        val ascii = "motdepasse-test-36"
        val accentue = "Éléphant à l'été"
        val emoji = "😀🔐 clé"
        // 200 caractères (unités UTF-16 = points de code ici) : plus long qu'un bloc HMAC.
        val long = "Vingt-six lettres, accents éàç et chiffres 0123456789 ; ".repeat(4).take(200)
        check(long.length == 200)
        val nfd = "Éléphant" // « Éléphant » décomposé : aucune normalisation n'est faite
        val tab = "deux  espaces\tet une tabulation"

        val clairAscii = "Bonjour, 36Note ! Liste de courses : pain, lait.".toByteArray()
        val clairAccentue = "Crème brûlée, façade, cœur, « guillemets » et ŒUVRE.".toByteArray()
        val clairEmoji = "Fusée 🚀, drapeau 🇫🇷, famille 👨‍👩‍👧 et 😀.".toByteArray()
        val clairAleatoire = octets(GRAINE_ALEATOIRE, 100 * 1024)

        val tous = listOf(
            Cas("ascii-210000-vide", ascii, Crypto.PBKDF2_ITERATIONS, ByteArray(0), true),
            Cas("ascii-120000-ascii", ascii, Crypto.LEGACY_PBKDF2_ITERATIONS, clairAscii, true),
            Cas("accentue-210000-accentue", accentue, Crypto.PBKDF2_ITERATIONS, clairAccentue, true),
            Cas("accentue-120000-emoji", accentue, Crypto.LEGACY_PBKDF2_ITERATIONS, clairEmoji, true),
            Cas("emoji-210000-emoji", emoji, Crypto.PBKDF2_ITERATIONS, clairEmoji, true),
            Cas("emoji-120000-ascii", emoji, Crypto.LEGACY_PBKDF2_ITERATIONS, clairAscii, true),
            Cas("long200-210000-aleatoire100k", long, Crypto.PBKDF2_ITERATIONS, clairAleatoire, false),
            Cas("long200-120000-accentue", long, Crypto.LEGACY_PBKDF2_ITERATIONS, clairAccentue, true),
            Cas("ascii-210000-un-octet-nul", ascii, Crypto.PBKDF2_ITERATIONS, byteArrayOf(0), false),
            Cas("accentue-nfd-210000-ascii", nfd, Crypto.PBKDF2_ITERATIONS, clairAscii, true),
            Cas("espaces-tabulation-120000-vide", tab, Crypto.LEGACY_PBKDF2_ITERATIONS, ByteArray(0), true),
            Cas("emoji-120000-accentue", emoji, Crypto.LEGACY_PBKDF2_ITERATIONS, clairAccentue, true)
        )

        val cas = buildJsonArray {
            tous.forEachIndexed { i, c ->
                val sel = octets(GRAINE_SELS + i, 16)
                val cle = Crypto.deriveKey(c.motDePasse, sel, c.iterations)
                val charge = if (c.texte) Crypto.encrypt(cle, String(c.clair, Charsets.UTF_8)) else Crypto.encrypt(cle, c.clair)
                // Le vecteur doit au moins se relire avec le code qui l'a produit.
                assertArrayEquals(c.clair, Crypto.decrypt(Crypto.deriveKey(c.motDePasse, sel, c.iterations), charge))
                assertEquals(12 + c.clair.size + 16, Crypto.unb64(charge).size)
                add(buildJsonObject {
                    put("nom", c.nom)
                    put("motDePasse", c.motDePasse)
                    put("sel", Crypto.b64(sel))
                    put("iterations", c.iterations)
                    put("cleDerivee", Crypto.b64(cle.encoded))
                    put("clair", Crypto.b64(c.clair))
                    if (c.texte) put("clairTexte", String(c.clair, Charsets.UTF_8))
                    put("charge", charge)
                })
            }
        }
        ecrire("chiffrement.json", buildJsonObject {
            entete(this, "Crypto.deriveKey (PBKDF2-HMAC-SHA256, 256 bits) puis Crypto.encrypt (AES-256-GCM, IV aléatoire de 12 octets).")
            put("graineClairAleatoire", GRAINE_ALEATOIRE)
            put("cas", cas)
        })
    }

    // ------------------------------------------------------------------ verrou.json

    @Test
    fun `verrou - LockInfo de createLock, bon et mauvais mot de passe`() {
        val essais = listOf(
            Triple("verrou-ascii", "coffre-fictif-2026", "coffre-fictif-2025"),
            Triple("verrou-accentue", "Éléphant à l'été", "Elephant a l'ete"),
            Triple("verrou-emoji", "😀🔐 clé", "😀🔓 clé")
        )
        val verrous = buildJsonArray {
            essais.forEach { (nom, bon, mauvais) ->
                val (lock, cle) = Crypto.createLock(bon)
                assertNotNull(Crypto.verify(lock, bon))
                assertNull(Crypto.verify(lock, mauvais))
                add(buildJsonObject {
                    put("nom", nom)
                    put("motDePasse", bon)
                    put("mauvaisMotDePasse", mauvais)
                    put("cleDerivee", Crypto.b64(cle.encoded))
                    put("lock", enJson(lock))
                    put("lockTexte", repoJson.encodeToString(LockInfo.serializer(), lock))
                })
            }
            // Un verrou d'avant l'enregistrement des itérations : le champ est absent, et vaut 120 000.
            val bon = "ancien-verrou-fictif"
            val sel = octets(GRAINE_SELS + 100, 16)
            val cle = Crypto.deriveKey(bon, sel, Crypto.LEGACY_PBKDF2_ITERATIONS)
            val complet = LockInfo(salt = Crypto.b64(sel), check = Crypto.encrypt(cle, JETON_CONTROLE))
            val sansIterations = JsonObject(enJson(complet).jsonObject.filterKeys { it != "iterations" })
            val texte = Json.encodeToString(JsonObject.serializer(), sansIterations)
            val relu = repoJson.decodeFromString(LockInfo.serializer(), texte)
            assertEquals(Crypto.LEGACY_PBKDF2_ITERATIONS, relu.iterations)
            assertNotNull(Crypto.verify(relu, bon))
            assertNull(Crypto.verify(relu, "ancien-verrou-fictiF"))
            add(buildJsonObject {
                put("nom", "verrou-ancien-sans-iterations")
                put("motDePasse", bon)
                put("mauvaisMotDePasse", "ancien-verrou-fictiF")
                put("cleDerivee", Crypto.b64(cle.encoded))
                put("lock", sansIterations)
                put("lockTexte", texte)
            })
        }
        ecrire("verrou.json", buildJsonObject {
            entete(this, "Crypto.createLock : sel aléatoire, 210 000 itérations, check = chiffré de « $JETON_CONTROLE ».")
            put("jetonControle", JETON_CONTROLE)
            put("verrous", verrous)
        })
    }

    // ------------------------------------------------------------------ note-protegee.json

    @Test
    fun `note protegee - encrypted produit par NoteAccess encodeBlocks`() {
        val motDePasse = "note-protegee-fictive-😀"
        val (lock, cle) = Crypto.createLock(motDePasse)
        val blocs = listOf(
            Block(id = "b0000000-0000-4000-8000-000000000001", text = "Code du portail inventé : 1234 ✅",
                spans = listOf(StyleSpan(start = 0, end = 4, bold = true))),
            Block(id = "b0000000-0000-4000-8000-000000000002", type = BlockType.BULLET, text = "première\ndeuxième 😀"),
            Block(id = "b0000000-0000-4000-8000-000000000003", type = BlockType.TABLE,
                table = TableData(rows = listOf(listOf("Site", "Identifiant"), listOf("exemple.test", "alice"))))
        )
        val acces = NoteAccess(app.repository)
        val encrypted = acces.encodeBlocks(cle, blocs)
        val item = Item(
            id = "a0000000-0000-4000-8000-0000000000a1", type = ItemType.NOTE, title = "Note protégée inventée",
            colorIndex = 3, createdAt = 1_767_225_600_000L, updatedAt = 1_767_312_000_000L,
            encrypted = encrypted, lockOwnerId = "a0000000-0000-4000-8000-0000000000a1", lock = lock
        )
        val clairJson = repoJson.encodeToString(listeBlocs, blocs)
        assertEquals(clairJson, Crypto.decryptToString(Crypto.verify(lock, motDePasse)!!, encrypted))
        acces.open(item.id, cle)
        assertEquals(blocs, acces.blocksOf(item))

        ecrire("note-protegee.json", buildJsonObject {
            entete(this, "Item protégé par son propre verrou ; encrypted = NoteAccess.encodeBlocks(clé, blocs).")
            put("motDePasse", motDePasse)
            put("cleDerivee", Crypto.b64(cle.encoded))
            put("item", enJson(item))
            put("itemTexte", repoJson.encodeToString(Item.serializer(), item))
            put("blocsEnClair", enJson(blocs))
            put("blocsEnClairTexte", clairJson)
        })
    }

    // ------------------------------------------------------------------ image.json

    @Test
    fun `image - PNG 2x2 enregistre par ImageStore enregistrerOctets`() {
        val png = png2x2()
        val ref = ImageStore.enregistrerOctets(app, png)
        assertNotNull("le PNG inventé doit être accepté", ref)
        ref!!
        assertEquals("image/png", ref.mime)
        assertEquals(2 to 2, ref.width to ref.height)
        val fichier = ImageStore.lireChiffre(app, ref.id)!!
        assertArrayEquals(png, ImageStore.lire(app, ref))

        ecrire("image.json", buildJsonObject {
            entete(this, "ImageStore.enregistrerOctets : clé de 32 octets aléatoire (ImageRef.key), fichier images/<id>.img = texte base64 de iv ‖ chiffré ‖ étiquette.")
            put("png", Crypto.b64(png))
            put("imageRef", enJson(ref))
            put("imageRefTexte", repoJson.encodeToString(ImageRef.serializer(), ref))
            put("nomFichier", "${ref.id}.img")
            put("contenuFichierImg", fichier)
        })
    }

    // ------------------------------------------------------------------ document.json + markdown.json

    private class Base(
        val items: List<Item>,
        val racine: Item,
        val sousDossier: Item,
        val coffre: Item,
        val cleCoffre: SecretKey,
        val motDePasseCoffre: String,
        val blocsProteges: List<Block>
    )

    private fun base(): Base {
        val imageClaire = ImageStore.enregistrerOctets(app, png2x2())!!
        val imageCoffre = ImageStore.enregistrerOctets(app, png2x2())!!.copy(largeurTelephone = 0.5f, largeurPc = 320)

        val racineId = "d0000000-0000-4000-8000-000000000001"
        val sousId = "d0000000-0000-4000-8000-000000000002"
        val coffreId = "d0000000-0000-4000-8000-000000000003"
        val jour = 86_400_000L
        val t0 = 1_752_570_000_000L // juillet 2025 (heure d'été à Paris)
        val hiver = 1_736_946_000_000L // janvier 2025 (heure d'hiver)

        val texteEmoji = "Café ☕ puis 😀 sourire, H2O et x2 ; fin."
        fun portion(mot: String) = texteEmoji.indexOf(mot).let { it to it + mot.length } // indices UTF-16
        val (sDeb, sFin) = portion("sourire")
        val (cDeb, cFin) = portion("Café")
        val (hDeb, hFin) = portion("2")
        val (xDeb, xFin) = portion("x2").let { (it.first + 1) to it.second }
        val (fDeb, fFin) = portion("fin")

        val blocsRiches = listOf(
            Block(id = "b1000000-0000-4000-8000-000000000001", text = texteEmoji, alignement = Alignement.CENTRE.name,
                spans = listOf(
                    StyleSpan(start = cDeb, end = cFin, bold = true, italic = true, underline = true, strike = true),
                    StyleSpan(start = sDeb, end = sFin, colorIndex = 4, highlight = 2, sizeStep = 2),
                    StyleSpan(start = hDeb, end = hFin, position = -1),
                    StyleSpan(start = xDeb, end = xFin, position = 1),
                    StyleSpan(start = fDeb, end = fFin, taillePt = 20, sizeStep = -1)
                )),
            Block(id = "b1000000-0000-4000-8000-000000000002", text = "Titre de paragraphe aligné à droite", alignement = Alignement.DROITE.name,
                spans = listOf(StyleSpan(start = 0, end = 5, bold = true, taillePt = 16))),
            Block(id = "b1000000-0000-4000-8000-000000000003", text = "Texte justifié.", alignement = Alignement.JUSTIFIE.name),
            Block(id = "b1000000-0000-4000-8000-000000000004", type = BlockType.BULLET, text = "farine\nœufs 🥚\nsucre", alignement = Alignement.CENTRE.name,
                spans = listOf(StyleSpan(start = 7, end = 11, italic = true))),
            Block(id = "b1000000-0000-4000-8000-000000000005", type = BlockType.NUMBERED, text = "préchauffer\nmélanger\ncuire 20 min"),
            Block(id = "b1000000-0000-4000-8000-000000000006", type = BlockType.TABLE,
                table = TableData(
                    rows = listOf(listOf("Ingrédient", "Quantité", "Note"), listOf("Farine | T55", "250 g", ""), listOf("Œufs 🥚", "3", "frais")),
                    headerRow = true,
                    cellSpans = mapOf(
                        "0:0" to listOf(StyleSpan(start = 0, end = 10, bold = true)),
                        "2:0" to listOf(StyleSpan(start = 0, end = 4, colorIndex = 1, highlight = 5)),
                        "1:1" to listOf(StyleSpan(start = 0, end = 3, underline = true, taillePt = 12))
                    )
                )),
            Block(id = "b1000000-0000-4000-8000-000000000007", type = BlockType.IMAGE, text = "Échantillon de couleurs", image = imageClaire),
            Block(id = "b1000000-0000-4000-8000-000000000008", type = BlockType.IMAGE, text = "", image = imageClaire.copy(version = 1, largeurPc = 120)),
            Block(id = "b1000000-0000-4000-8000-000000000009", type = BlockType.TABLE,
                table = TableData(rows = listOf(listOf("sans", "en-tête")), headerRow = false))
        )

        val motDePasseCoffre = "Coffre inventé 🔐 2026"
        val (lockCoffre, cleCoffre) = Crypto.createLock(motDePasseCoffre)
        val blocsProteges = listOf(
            Block(id = "b2000000-0000-4000-8000-000000000001", text = "Secret inventé : la clé est sous le pot de fleurs 🌷",
                spans = listOf(StyleSpan(start = 0, end = 6, bold = true, colorIndex = 2))),
            Block(id = "b2000000-0000-4000-8000-000000000002", type = BlockType.IMAGE, text = "Plan fictif", image = imageCoffre)
        )
        val acces = NoteAccess(app.repository)

        val racine = Item(id = racineId, type = ItemType.FOLDER, title = "Carnet de bord", colorIndex = 1,
            createdAt = hiver, updatedAt = t0, openedAt = t0 + jour, position = 0)
        val sous = Item(id = sousId, parentId = racineId, type = ItemType.FOLDER, title = "Recettes", colorIndex = 5,
            createdAt = hiver, updatedAt = t0, position = 1)
        val coffre = Item(id = coffreId, parentId = racineId, type = ItemType.FOLDER, title = "Zèbre (coffre)",
            createdAt = hiver, updatedAt = t0,
            lock = lockCoffre.copy(biometric = Crypto.b64(octets(GRAINE_SELS + 200, 60)), autoRelock = true),
            lockOwnerId = coffreId, position = 2)

        val items = listOf(
            racine, sous, coffre,
            Item(id = "e0000000-0000-4000-8000-000000000001", parentId = sousId, type = ItemType.NOTE, title = "Gâteau de démonstration",
                colorIndex = 2, createdAt = hiver, updatedAt = t0, openedAt = t0 + 2 * jour, position = 0,
                blocks = blocsRiches, imageIds = listOf(imageClaire.id)),
            Item(id = "e0000000-0000-4000-8000-000000000002", parentId = racineId, type = ItemType.NOTE, title = "Été : épinglée",
                createdAt = hiver, updatedAt = hiver, pinned = true, position = 3,
                blocks = listOf(Block(id = "b3000000-0000-4000-8000-000000000001", text = "Note épinglée en heure d'hiver."))),
            Item(id = "e0000000-0000-4000-8000-000000000003", parentId = racineId, type = ItemType.NOTE, title = "abricot temporaire",
                createdAt = t0, updatedAt = t0, expiresAt = t0 + 7 * jour, position = 4,
                blocks = listOf(Block(id = "b3000000-0000-4000-8000-000000000002", type = BlockType.BULLET, text = "à jeter dans une semaine"))),
            Item(id = "e0000000-0000-4000-8000-000000000004", parentId = racineId, type = ItemType.NOTE, title = "",
                createdAt = t0, updatedAt = t0 + 3_600_000L, position = 5,
                blocks = listOf(Block(id = "b3000000-0000-4000-8000-000000000003", text = "Note sans titre."))),
            Item(id = "e0000000-0000-4000-8000-000000000005", parentId = coffreId, type = ItemType.NOTE, title = "Note du coffre",
                createdAt = t0, updatedAt = t0, lockOwnerId = coffreId,
                encrypted = acces.encodeBlocks(cleCoffre, blocsProteges), imageIds = listOf(imageCoffre.id)),
            Item(id = "e0000000-0000-4000-8000-000000000006", parentId = null, type = ItemType.NOTE, title = "Note à la racine",
                createdAt = t0, updatedAt = t0, position = 1,
                blocks = listOf(Block(id = "b3000000-0000-4000-8000-000000000004", type = BlockType.NUMBERED, text = "un")))
        )
        return Base(items, racine, sous, coffre, cleCoffre, motDePasseCoffre, blocsProteges)
    }

    @Test
    fun `document et markdown - Exporter toNote36, noteToMarkdown, folderToMarkdown`() {
        val b = base()
        val images = Exporter.imagesPour(app, b.items).toMap()
        assertEquals(2, images.size)
        val texte = Exporter.toNote36(b.items, images)
        val document = repoJson.decodeFromString(Note36Document.serializer(), texte)
        assertEquals(b.items, document.items)

        ecrire("document.json", buildJsonObject {
            entete(this, "Exporter.toNote36(items, Exporter.imagesPour(…)) : contenu exact d'un fichier .36note.")
            put("note36Texte", texte)
            put("note36", repoJson.parseToJsonElement(texte))
            putJsonObject("motsDePasse") { put(b.coffre.id, b.motDePasseCoffre) }
            putJsonObject("blocsEnClair") { put("e0000000-0000-4000-8000-000000000005", enJson(b.blocsProteges)) }
        })

        val ferme = NoteAccess(app.repository)
        val ouvert = NoteAccess(app.repository).apply { open(b.coffre.id, b.cleCoffre) }
        val notes = buildJsonArray {
            b.items.filter { it.isNote }.forEach { note ->
                val blocs = ouvert.blocksOf(note).orEmpty()
                add(buildJsonObject {
                    put("id", note.id)
                    put("markdown", Exporter.noteToMarkdown(note, blocs))
                })
            }
        }
        val dossiers = buildJsonArray {
            listOf(b.racine, b.sousDossier, b.coffre).forEach { dossier ->
                add(buildJsonObject {
                    put("id", dossier.id)
                    put("markdownVerrouille", Exporter.folderToMarkdown(dossier, b.items) { ferme.blocksOf(it) })
                    put("markdownDeverrouille", Exporter.folderToMarkdown(dossier, b.items) { ouvert.blocksOf(it) })
                })
            }
        }
        ecrire("markdown.json", buildJsonObject {
            entete(this, "Exporter.noteToMarkdown et Exporter.folderToMarkdown sur les éléments de document.json.")
            put("fuseau", FUSEAU)
            put("formatDate", "dd/MM/yyyy HH:mm")
            put("localeDate", "fr-FR")
            put("dateReference", "Item.updatedAt (epoch ms) ; s'il vaut 0, l'heure courante — aucun vecteur n'est dans ce cas.")
            put("notes", notes)
            put("dossiers", dossiers)
        })
    }

    private companion object {
        const val FUSEAU = "Europe/Paris"
        const val GRAINE_ALEATOIRE = 36_2026L
        const val GRAINE_SELS = 1_000L
        /** Recopié de `Crypto.CHECK_TOKEN` (privé) ; le verrou ancien prouve que c'est le bon. */
        const val JETON_CONTROLE = "36note-unlock-check-v1"
    }
}
