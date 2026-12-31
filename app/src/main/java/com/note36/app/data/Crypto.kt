package com.note36.app.data

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Chiffrement réel des notes protégées.
 *
 * - Le mot de passe est transformé en clé AES-256 via PBKDF2-HMAC-SHA256.
 * - Le contenu est chiffré en AES/GCM (confidentialité + intégrité : un mauvais mot de passe
 *   échoue à la vérification du tag).
 * - Le mot de passe n'est jamais stocké : seul un jeton de contrôle chiffré est conservé.
 * - En option, la clé dérivée peut être enveloppée par une clé du Keystore Android exigeant
 *   une authentification biométrique forte.
 *
 * Le nombre d'itérations est enregistré dans chaque [LockInfo] : il peut donc être relevé
 * pour les nouveaux verrous sans rendre illisibles les notes déjà protégées.
 */
object Crypto {

    private const val CHECK_TOKEN = "36note-unlock-check-v1"
    private const val ANDROID_KEYSTORE = "AndroidKeyStore"
    private const val BIO_KEY_ALIAS = "note36_biometric_key"

    /** Itérations des verrous créés avant que le nombre ne soit enregistré dans le fichier. */
    const val LEGACY_PBKDF2_ITERATIONS = 120_000

    /** Itérations pour tout nouveau verrou (compromis sécurité / réactivité sur téléphone). */
    const val PBKDF2_ITERATIONS = 210_000

    private const val KEY_BITS = 256
    private const val GCM_TAG_BITS = 128
    private const val IV_LENGTH = 12

    // ---------------------------------------------------------------- utilitaires

    fun b64(data: ByteArray): String = Base64.encodeToString(data, Base64.NO_WRAP)

    fun unb64(value: String): ByteArray = Base64.decode(value, Base64.NO_WRAP)

    private fun randomBytes(size: Int): ByteArray = ByteArray(size).also { SecureRandom().nextBytes(it) }

    // ---------------------------------------------------------------- clé / mot de passe

    fun newSalt(): ByteArray = randomBytes(16)

    fun deriveKey(
        password: String,
        salt: ByteArray,
        iterations: Int = PBKDF2_ITERATIONS
    ): SecretKey {
        val spec = PBEKeySpec(password.toCharArray(), salt, iterations, KEY_BITS)
        val factory = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
        val encoded = factory.generateSecret(spec).encoded
        spec.clearPassword()
        return SecretKeySpec(encoded, "AES")
    }

    fun keyFromBytes(bytes: ByteArray): SecretKey = SecretKeySpec(bytes, "AES")

    // ---------------------------------------------------------------- chiffrement

    fun encrypt(key: SecretKey, plain: ByteArray): String {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val iv = cipher.iv
        val cipherText = cipher.doFinal(plain)
        return b64(iv + cipherText)
    }

    fun encrypt(key: SecretKey, plain: String): String = encrypt(key, plain.toByteArray(Charsets.UTF_8))

    fun decrypt(key: SecretKey, payload: String): ByteArray {
        val raw = unb64(payload)
        require(raw.size > IV_LENGTH) { "Charge chiffrée invalide" }
        val iv = raw.copyOfRange(0, IV_LENGTH)
        val cipherText = raw.copyOfRange(IV_LENGTH, raw.size)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(GCM_TAG_BITS, iv))
        return cipher.doFinal(cipherText)
    }

    fun decryptToString(key: SecretKey, payload: String): String =
        String(decrypt(key, payload), Charsets.UTF_8)

    // ---------------------------------------------------------------- verrou

    /** Crée les informations de verrouillage pour un mot de passe donné. */
    fun createLock(password: String): Pair<LockInfo, SecretKey> {
        val salt = newSalt()
        val key = deriveKey(password, salt, PBKDF2_ITERATIONS)
        val check = encrypt(key, CHECK_TOKEN)
        return LockInfo(salt = b64(salt), check = check, iterations = PBKDF2_ITERATIONS) to key
    }

    /** Retourne la clé si le mot de passe est correct, null sinon. */
    fun verify(lock: LockInfo, password: String): SecretKey? = try {
        val key = deriveKey(password, unb64(lock.salt), lock.iterations)
        if (decryptToString(key, lock.check) == CHECK_TOKEN) key else null
    } catch (t: Throwable) {
        null
    }

    /** Vérifie qu'une clé brute (issue du déverrouillage biométrique) est valide. */
    fun verifyKeyBytes(lock: LockInfo, keyBytes: ByteArray): SecretKey? = try {
        val key = keyFromBytes(keyBytes)
        if (decryptToString(key, lock.check) == CHECK_TOKEN) key else null
    } catch (t: Throwable) {
        null
    }

    // ---------------------------------------------------------------- Keystore / biométrie

    private fun biometricKey(): SecretKey {
        val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (keyStore.getKey(BIO_KEY_ALIAS, null) as? SecretKey)?.let { return it }

        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val builder = KeyGenParameterSpec.Builder(
            BIO_KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(KEY_BITS)
            .setUserAuthenticationRequired(true)
            .setInvalidatedByBiometricEnrollment(true)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            builder.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
        }
        generator.init(builder.build())
        return generator.generateKey()
    }

    fun deleteBiometricKey() {
        runCatching {
            KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }.deleteEntry(BIO_KEY_ALIAS)
        }
    }

    /** Cipher à passer à BiometricPrompt pour envelopper la clé d'une note. */
    fun biometricEncryptCipher(): Cipher = Cipher.getInstance("AES/GCM/NoPadding").apply {
        try {
            init(Cipher.ENCRYPT_MODE, biometricKey())
        } catch (e: KeyPermanentlyInvalidatedException) {
            // Une empreinte ajoutée ou retirée annule la clé pour toujours. Elle n'ouvre plus rien :
            // on en crée une autre, sinon la biométrie resterait « indisponible » à jamais.
            deleteBiometricKey()
            init(Cipher.ENCRYPT_MODE, biometricKey())
        }
    }

    /** Cipher à passer à BiometricPrompt pour désenvelopper la clé d'une note. */
    fun biometricDecryptCipher(payload: String): Cipher {
        val raw = unb64(payload)
        require(raw.size > IV_LENGTH) { "Enveloppe biométrique invalide" }
        val iv = raw.copyOfRange(0, IV_LENGTH)
        return Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(Cipher.DECRYPT_MODE, biometricKey(), GCMParameterSpec(GCM_TAG_BITS, iv))
        }
    }

    /** Termine l'enveloppement après authentification biométrique. */
    fun wrapWithBiometricCipher(cipher: Cipher, keyBytes: ByteArray): String =
        b64(cipher.iv + cipher.doFinal(keyBytes))

    /** Termine le désenveloppement après authentification biométrique. */
    fun unwrapWithBiometricCipher(cipher: Cipher, payload: String): ByteArray {
        val raw = unb64(payload)
        require(raw.size > IV_LENGTH) { "Enveloppe biométrique invalide" }
        return cipher.doFinal(raw.copyOfRange(IV_LENGTH, raw.size))
    }
}
