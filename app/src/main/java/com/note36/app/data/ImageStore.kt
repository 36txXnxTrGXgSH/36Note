package com.note36.app.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.File
import java.security.SecureRandom
import java.util.UUID

/**
 * Les images des notes : où elles vivent, et pourquoi elles sont chiffrées même hors d'un coffre.
 *
 * ## Un fichier par image, jamais dans le JSON
 * Le contenu d'une note est réécrit à chaque frappe. Y glisser une image en base64 ferait
 * réécrire — et rechiffrer — plusieurs centaines de kilo-octets à chaque caractère tapé. Les
 * images vivent donc dans `filesDir/images/`, un fichier chacune, et le bloc ne porte qu'une
 * référence.
 *
 * ## ⚠️ Chaque image a sa propre clé, et cette clé vit dans le bloc
 * C'est la décision qui rend tout le reste simple. L'image est chiffrée en AES-GCM avec une clé
 * tirée au hasard pour elle seule, et cette clé est rangée **dans le bloc** ([ImageRef.key]).
 *
 * Trois conséquences, toutes voulues :
 *
 * 1. **Une note protégée protège ses images sans traitement particulier.** Le bloc est chiffré
 *    avec la clé du coffre, donc la clé de l'image l'est aussi : sans le mot de passe, le
 *    fichier est un bloc d'octets illisible.
 * 2. **Déplacer une note d'un coffre à un autre ne rechiffre aucune image.** La clé voyage avec
 *    le bloc. Sans cela, chaque `moveItem`, `setLock` et `removeLock` aurait dû relire, déchiffrer
 *    et réécrire tous les fichiers d'images du sous-arbre — un parcours lourd, et surtout un
 *    quatrième endroit où le chiffrement pouvait diverger.
 * 3. **L'export `.36note` transporte les fichiers tels quels**, chiffrés. Une note protégée
 *    exportée reste protégée, image comprise, sans que l'export ait à connaître le moindre
 *    mot de passe.
 *
 * Pour une note **non protégée**, la clé est en clair dans le fichier de notes : l'image n'est
 * donc pas plus secrète que le texte qui l'entoure, ce qui est cohérent. Le chiffrement du
 * fichier reste utile — il évite qu'une image apparaisse dans une galerie ou un indexeur qui
 * fouillerait le stockage privé.
 */
object ImageStore {

    private const val TAG = "36NoteImages"
    private const val DOSSIER = "images"

    /*
     * ⚠️ La résolution d'origine est conservée (1.24).
     *
     * Jusqu'à la 1.23, toute image était ramenée à 2048 pixels de côté et réencodée en JPEG : une
     * capture de 3440 × 1440 devenait 2048 × 857, et sa « taille d'origine » dans la note n'était
     * plus la sienne. Désormais le fichier reçu est gardé **tel quel** (JPEG, PNG, WEBP, GIF) ;
     * seules ses métadonnées EXIF (position GPS, appareil…) sont retirées d'un JPEG, sans toucher
     * aux pixels. Il n'est réencodé — à pleine résolution — que s'il le faut : photo à redresser
     * d'après l'EXIF, format que le navigateur ne lit pas (HEIC, BMP), ou fichier démesuré.
     */

    /** Au-delà, le fichier est réencodé : garde-fou pour la mémoire, la sauvegarde et le pont. */
    const val OCTETS_MAX = 16 * 1024 * 1024

    /** Côté maximal d'une image qu'il faut réencoder : au-delà, la décoder ferait tomber le téléphone. */
    const val COTE_SECURITE = 8192

    /** Qualité JPEG quand il faut réencoder : visuellement identique à l'original. */
    private const val QUALITE = 92

    private fun dossier(context: Context): File =
        File(context.applicationContext.filesDir, DOSSIER).apply { mkdirs() }

    /** [id] peut venir d'un fichier reçu : il ne doit pas désigner un autre dossier (`../`). */
    fun fichier(context: Context, id: String): File {
        require(id.isNotEmpty() && id.all { it.isLetterOrDigit() || it == '-' || it == '_' }) { "identifiant d'image refusé" }
        return File(dossier(context), "$id.img")
    }

    /** Identifiants des images dont ce téléphone a le fichier. */
    fun presentes(context: Context): Set<String> =
        dossier(context).list().orEmpty().filter { it.endsWith(".img") }.mapTo(HashSet()) { it.removeSuffix(".img") }

    fun existe(context: Context, id: String): Boolean = runCatching { fichier(context, id).exists() }.getOrDefault(false)

    /**
     * Enregistre une image choisie par l'utilisateur, et retourne la référence à poser dans le
     * bloc. `null` si l'image est illisible — un fichier corrompu ou un format inconnu ne doit
     * pas faire tomber l'éditeur.
     */
    fun enregistrer(context: Context, source: Uri): ImageRef? = try {
        val brut = context.contentResolver.openInputStream(source)?.use { it.readBytes() }
        if (brut == null) null else enregistrerOctets(context, brut)
    } catch (t: Throwable) {
        Log.e(TAG, "Lecture de l'image impossible", t)
        null
    }

    /**
     * Ces octets ressemblent-ils à une image ?
     *
     * ## Pourquoi ne pas se contenter du décodeur
     * `BitmapFactory` renvoie `null` sur des octets quelconques, et c'est bien la garde de fond.
     * Mais elle arrive **après** avoir confié au décodeur système un contenu venu du réseau —
     * les décodeurs d'images sont historiquement une source de failles, et le pont web accepte
     * désormais des envois depuis un navigateur. Reconnaître d'abord une signature connue coûte
     * huit octets et évite de faire analyser n'importe quoi.
     *
     * La liste couvre ce qu'un téléphone ou un navigateur produisent : JPEG, PNG, GIF, WEBP,
     * BMP, et les conteneurs `ftyp` (HEIC, AVIF) que produisent les appareils photo récents.
     */
    fun ressembleAUneImage(octets: ByteArray): Boolean {
        if (octets.size < 12) return false
        fun octet(index: Int) = octets[index].toInt() and 0xFF
        fun texteA(index: Int, attendu: String) =
            attendu.indices.all { index + it < octets.size && octet(index + it) == attendu[it].code }

        return when {
            octet(0) == 0xFF && octet(1) == 0xD8 && octet(2) == 0xFF -> true              // JPEG
            octet(0) == 0x89 && texteA(1, "PNG") -> true                                   // PNG
            texteA(0, "GIF8") -> true                                                      // GIF
            texteA(0, "RIFF") && texteA(8, "WEBP") -> true                                 // WEBP
            texteA(0, "BM") -> true                                                        // BMP
            texteA(4, "ftyp") -> true                                                      // HEIC, AVIF
            else -> false
        }
    }

    /** Même chose à partir d'octets déjà en mémoire (import d'une sauvegarde, collage…). */
    fun enregistrerOctets(context: Context, brut: ByteArray): ImageRef? {
        if (!ressembleAUneImage(brut)) return null
        return try {
            val preparee = preparer(brut) ?: return null
            val cle = ByteArray(32).also { SecureRandom().nextBytes(it) }
            val id = UUID.randomUUID().toString()
            val chiffre = Crypto.encrypt(Crypto.keyFromBytes(cle), preparee.octets)
            if (!remplacerChiffre(context, id, chiffre)) return null
            ImageRef(
                id = id,
                key = Crypto.b64(cle),
                mime = preparee.mime,
                width = preparee.largeur,
                height = preparee.hauteur
            )
        } catch (t: Throwable) {
            Log.e(TAG, "Enregistrement de l'image impossible", t)
            null
        }
    }

    /**
     * Réinstalle une image reçue dans une sauvegarde : les octets sont **déjà chiffrés**, on les
     * repose tels quels. Les déchiffrer pour les rechiffrer supposerait de connaître la clé,
     * donc d'avoir ouvert la note — or une sauvegarde s'importe sans mot de passe.
     */
    fun reposerChiffre(context: Context, id: String, contenuChiffre: String): Boolean = try {
        // Une image déjà présente n'est pas réécrite : le même identifiant désigne le même
        // contenu, et réécrire ferait perdre l'original si l'archive était tronquée. Seule
        // exception, un fichier resté à moitié écrit : il est le début exact du contenu reçu.
        val present = lireChiffre(context, id)
        val incomplet = present != null && present.length < contenuChiffre.length && contenuChiffre.startsWith(present)
        if (present == null || incomplet) remplacerChiffre(context, id, contenuChiffre) else true
    } catch (t: Throwable) {
        Log.e(TAG, "Réinstallation de l'image $id impossible", t)
        false
    }

    /**
     * Pose ou **remplace** une image reçue chiffrée d'une synchronisation (rotation faite sur le
     * PC : même identifiant, contenu nouveau). Écriture atomique : fichier temporaire puis
     * renommage, l'ancienne image reste intacte en cas d'échec.
     */
    fun remplacerChiffre(context: Context, id: String, contenuChiffre: String): Boolean = try {
        val cible = fichier(context, id)
        cible.parentFile?.mkdirs()
        val temporaire = File.createTempFile("$id-", ".tmp", cible.parentFile)
        try {
            temporaire.ecrireSurLeSupport(contenuChiffre)
            if (!temporaire.renameTo(cible)) {
                cible.delete()
                if (!temporaire.renameTo(cible)) error("renommage impossible")
            }
        } finally {
            temporaire.delete()
        }
        true
    } catch (t: Throwable) {
        Log.e(TAG, "Remplacement de l'image $id impossible", t)
        false
    }

    /** Contenu chiffré tel qu'il est sur le disque, pour l'export. `null` si le fichier manque. */
    fun lireChiffre(context: Context, id: String): String? = try {
        val f = fichier(context, id)
        if (f.exists()) f.readText() else null
    } catch (t: Throwable) {
        Log.e(TAG, "Lecture du fichier de l'image $id impossible", t)
        null
    }

    /** Octets déchiffrés, prêts à être affichés. `null` si le fichier ou la clé sont mauvais. */
    fun lire(context: Context, reference: ImageRef): ByteArray? = try {
        val contenu = lireChiffre(context, reference.id)
        if (contenu == null) null
        else Crypto.decrypt(Crypto.keyFromBytes(Crypto.unb64(reference.key)), contenu)
    } catch (t: Throwable) {
        Log.e(TAG, "Déchiffrement de l'image ${reference.id} impossible", t)
        null
    }

    /**
     * Efface les fichiers de ces images.
     *
     * ⚠️ Appelé **uniquement** quand on a pu lire la note qui les portait. Une note protégée et
     * fermée ne livre pas ses blocs, donc pas ses identifiants d'images : le ménage ne peut pas
     * savoir ce qui lui appartient. Il vaut mille fois mieux laisser sur le disque quelques
     * fichiers chiffrés et orphelins — illisibles et minuscules — que d'effacer l'image d'une
     * note bien vivante parce qu'elle était verrouillée au mauvais moment.
     */
    fun effacer(context: Context, ids: Collection<String>) {
        ids.forEach { id ->
            runCatching { fichier(context, id).delete() }
        }
    }

    /**
     * Copie d'une image, pour des cellules copiées puis collées (1.27, D-064) : **un nouveau
     * fichier, avec sa propre clé**, jamais deux références au même fichier — effacer l'une
     * détruirait l'autre. Les octets déchiffrés sont recopiés tels quels (aucun réencodage, la
     * résolution reste celle de l'original). `null` si l'original est illisible.
     */
    fun dupliquer(context: Context, reference: ImageRef): ImageRef? = try {
        val octets = lire(context, reference)
        if (octets == null) null
        else {
            val cle = ByteArray(32).also { SecureRandom().nextBytes(it) }
            val id = UUID.randomUUID().toString()
            if (remplacerChiffre(context, id, Crypto.encrypt(Crypto.keyFromBytes(cle), octets)))
                reference.copy(id = id, key = Crypto.b64(cle), version = 0)
            else null
        }
    } catch (t: Throwable) {
        Log.e(TAG, "Copie de l'image ${reference.id} impossible", t)
        null
    }

    /** Efface tout : réservé à « Supprimer toutes les notes et dossiers ». */
    fun toutEffacer(context: Context) {
        runCatching { dossier(context).listFiles()?.forEach { it.delete() } }
    }

    /**
     * Fait pivoter une image d'un quart de tour (`quarts` = 1 à droite, -1 à gauche).
     *
     * Le fichier est réécrit **sous le même identifiant et avec la même clé** : aucune autre note,
     * aucune sauvegarde ne référence un fichier qui disparaîtrait. Seules les dimensions et le
     * compteur [ImageRef.version] changent. `null` si l'image est illisible.
     */
    fun pivoter(context: Context, reference: ImageRef, quarts: Int): ImageRef? = try {
        val octets = lire(context, reference) ?: return null
        val mesure = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(octets, 0, octets.size, mesure)
        val options = BitmapFactory.Options().apply { inSampleSize = echantillon(mesure.outWidth, mesure.outHeight) }
        val image = BitmapFactory.decodeByteArray(octets, 0, octets.size, options) ?: return null
        val matrice = android.graphics.Matrix().apply { postRotate(90f * quarts) }
        val tournee = Bitmap.createBitmap(image, 0, 0, image.width, image.height, matrice, true)
        // Un PNG reste un PNG (sa transparence avec) ; le reste repart en JPEG, à pleine résolution.
        val enPng = reference.mime == "image/png"
        val sortie = ByteArrayOutputStream()
        tournee.compress(if (enPng) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, QUALITE, sortie)
        val cle = Crypto.keyFromBytes(Crypto.unb64(reference.key))
        // Jamais sur place : c'est la seule copie de la photo, une écriture coupée la détruirait.
        val ecrite = remplacerChiffre(context, reference.id, Crypto.encrypt(cle, sortie.toByteArray()))
        val resultat = reference.copy(
            width = tournee.width, height = tournee.height, version = reference.version + 1,
            mime = if (enPng) "image/png" else "image/jpeg"
        )
        if (tournee !== image) tournee.recycle()
        image.recycle()
        resultat.takeIf { ecrite }
    } catch (t: Throwable) {
        Log.e(TAG, "Rotation de l'image ${reference.id} impossible", t)
        null
    }

    /**
     * Orientation enregistrée par l'appareil photo (EXIF), en matrice à appliquer.
     *
     * ⚠️ Un téléphone écrit souvent la photo « couchée » et note dans l'EXIF de quel côté la
     * redresser. Le décodeur ignore cette note : sans elle, ces photos arrivaient de travers dans
     * les notes (1.17).
     */
    private fun redressement(brut: ByteArray): android.graphics.Matrix? {
        val orientation = runCatching {
            android.media.ExifInterface(java.io.ByteArrayInputStream(brut))
                .getAttributeInt(android.media.ExifInterface.TAG_ORIENTATION, android.media.ExifInterface.ORIENTATION_NORMAL)
        }.getOrDefault(android.media.ExifInterface.ORIENTATION_NORMAL)
        val m = android.graphics.Matrix()
        when (orientation) {
            android.media.ExifInterface.ORIENTATION_ROTATE_90 -> m.postRotate(90f)
            android.media.ExifInterface.ORIENTATION_ROTATE_180 -> m.postRotate(180f)
            android.media.ExifInterface.ORIENTATION_ROTATE_270 -> m.postRotate(270f)
            android.media.ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> m.postScale(-1f, 1f)
            android.media.ExifInterface.ORIENTATION_FLIP_VERTICAL -> m.postScale(1f, -1f)
            android.media.ExifInterface.ORIENTATION_TRANSPOSE -> { m.postRotate(90f); m.postScale(-1f, 1f) }
            android.media.ExifInterface.ORIENTATION_TRANSVERSE -> { m.postRotate(270f); m.postScale(-1f, 1f) }
            else -> return null
        }
        return m
    }

    /** Identifiants des images référencées par ces blocs, cellules de tableau comprises (D-064). */
    fun referencees(blocs: List<Block>): List<String> = idsDesImages(blocs)

    // ---------------------------------------------------------------- redimensionnement

    private class Preparee(val octets: ByteArray, val mime: String, val largeur: Int, val hauteur: Int)

    /** Type d'un fichier que le navigateur et le téléphone savent afficher tel quel ; `null` sinon. */
    internal fun typeConserve(octets: ByteArray): String? {
        if (octets.size < 12) return null
        fun octet(i: Int) = octets[i].toInt() and 0xFF
        fun texteA(i: Int, attendu: String) = attendu.indices.all { i + it < octets.size && octet(i + it) == attendu[it].code }
        return when {
            octet(0) == 0xFF && octet(1) == 0xD8 && octet(2) == 0xFF -> "image/jpeg"
            octet(0) == 0x89 && texteA(1, "PNG") -> "image/png"
            texteA(0, "GIF8") -> "image/gif"
            texteA(0, "RIFF") && texteA(8, "WEBP") -> "image/webp"
            else -> null
        }
    }

    /**
     * Prépare les octets à enregistrer : **l'original**, à sa résolution, chaque fois que
     * possible (voir l'en-tête de [ImageStore]). Le décodeur ne lit ici que les dimensions — ce
     * qui suffit à refuser ce qui n'est pas une image.
     */
    private fun preparer(brut: ByteArray): Preparee? {
        val mesure = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(brut, 0, brut.size, mesure)
        if (mesure.outWidth <= 0 || mesure.outHeight <= 0) return null
        val type = typeConserve(brut)
        if (type != null && brut.size <= OCTETS_MAX && redressement(brut) == null) {
            val octets = if (type == "image/jpeg") sansMetadonnees(brut) else brut
            return Preparee(octets, type, mesure.outWidth, mesure.outHeight)
        }
        return reencoder(brut, mesure.outWidth, mesure.outHeight)
    }

    /**
     * Retire d'un JPEG ses segments de métadonnées — APP1 (EXIF, XMP : position GPS, appareil,
     * date) et APP13 (IPTC) — **sans toucher aux pixels** : les segments sont recopiés tels quels,
     * à l'exception de ceux-là. Le profil de couleur (APP2) est gardé. Un fichier mal formé est
     * rendu intact plutôt que tronqué.
     */
    internal fun sansMetadonnees(jpeg: ByteArray): ByteArray {
        fun octet(i: Int) = jpeg[i].toInt() and 0xFF
        if (jpeg.size < 4 || octet(0) != 0xFF || octet(1) != 0xD8) return jpeg
        val sortie = ByteArrayOutputStream(jpeg.size)
        sortie.write(jpeg, 0, 2)
        var i = 2
        while (i + 3 < jpeg.size) {
            if (octet(i) != 0xFF) return jpeg
            val marqueur = octet(i + 1)
            when {
                marqueur == 0xFF -> { i++; continue }                       // octet de remplissage
                marqueur == 0xDA -> {                                       // début des données
                    sortie.write(jpeg, i, jpeg.size - i)
                    return sortie.toByteArray()
                }
                marqueur in 0xD0..0xD7 || marqueur == 0x01 -> { sortie.write(jpeg, i, 2); i += 2 }
                else -> {
                    val longueur = (octet(i + 2) shl 8) or octet(i + 3)
                    if (longueur < 2 || i + 2 + longueur > jpeg.size) return jpeg
                    if (marqueur != 0xE1 && marqueur != 0xED) sortie.write(jpeg, i, 2 + longueur)
                    i += 2 + longueur
                }
            }
        }
        return jpeg
    }

    /**
     * Décode puis réencode en JPEG, **à pleine résolution** — redressée d'après l'EXIF. Seul un
     * côté de plus de [COTE_SECURITE] pixels est réduit, par garde-fou pour la mémoire.
     *
     * Le décodage se fait en deux passes : la première (dans [preparer]) ne lit que les
     * dimensions, la seconde sous-échantillonne si l'image dépasse le garde-fou.
     */
    private fun reencoder(brut: ByteArray, largeur: Int, hauteur: Int): Preparee? {
        val options = BitmapFactory.Options().apply { inSampleSize = echantillon(largeur, hauteur) }
        val decodee = BitmapFactory.decodeByteArray(brut, 0, brut.size, options) ?: return null
        val image = redressement(brut)?.let { m ->
            Bitmap.createBitmap(decodee, 0, 0, decodee.width, decodee.height, m, true)
                .also { if (it !== decodee) decodee.recycle() }
        } ?: decodee

        val sortie = ByteArrayOutputStream()
        image.compress(Bitmap.CompressFormat.JPEG, QUALITE, sortie)
        val resultat = Preparee(sortie.toByteArray(), "image/jpeg", image.width, image.height)
        image.recycle()
        return resultat
    }

    private fun echantillon(largeur: Int, hauteur: Int): Int {
        var facteur = 1
        while (maxOf(largeur, hauteur) / facteur > COTE_SECURITE) facteur *= 2
        return facteur
    }
}
