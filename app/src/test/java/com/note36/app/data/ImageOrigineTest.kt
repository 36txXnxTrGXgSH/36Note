package com.note36.app.data

import android.graphics.Bitmap
import android.graphics.Color
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Les images gardent leur résolution d'origine (1.24) : plus de réduction à 2048 px. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ImageOrigineTest {

    private val app = ApplicationProvider.getApplicationContext<Note36App>()

    private fun encoder(largeur: Int, hauteur: Int, format: Bitmap.CompressFormat): ByteArray {
        val bitmap = Bitmap.createBitmap(largeur, hauteur, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(200, 220, 230)) }
        return ByteArrayOutputStream().also { bitmap.compress(format, 90, it) }.toByteArray()
    }

    @Test
    fun `une capture 3440 x 1440 garde sa resolution et ses octets`() {
        val png = encoder(3440, 1440, Bitmap.CompressFormat.PNG)
        val reference = ImageStore.enregistrerOctets(app, png)!!
        assertEquals(3440 to 1440, reference.width to reference.height)
        assertEquals("image/png", reference.mime)
        // Le fichier enregistré est l'original, octet pour octet.
        assertArrayEquals(png, ImageStore.lire(app, reference))
    }

    @Test
    fun `un JPEG est garde tel quel, sans ses metadonnees EXIF`() {
        val jpeg = encoder(2600, 1200, Bitmap.CompressFormat.JPEG)
        // Un segment APP1 « Exif » glissé après le marqueur de début (là où l'appareil photo
        // écrit position GPS, modèle, date…).
        val charge = "Exif\u0000\u0000GPS 48.85N 2.35E".toByteArray(Charsets.ISO_8859_1)
        val app1 = byteArrayOf(0xFF.toByte(), 0xE1.toByte(), ((charge.size + 2) shr 8).toByte(), ((charge.size + 2) and 0xFF).toByte()) + charge
        val avecExif = jpeg.copyOfRange(0, 2) + app1 + jpeg.copyOfRange(2, jpeg.size)

        val reference = ImageStore.enregistrerOctets(app, avecExif)!!
        assertEquals(2600 to 1200, reference.width to reference.height)
        assertEquals("image/jpeg", reference.mime)
        val relu = ImageStore.lire(app, reference)!!
        assertFalse("la position GPS doit être retirée", String(relu, Charsets.ISO_8859_1).contains("GPS 48.85N"))
        // Seul le segment de métadonnées est parti : le reste est l'original, à l'identique.
        assertArrayEquals(jpeg, relu)
    }

    @Test
    fun `un JPEG mal forme est rendu intact plutot que tronque`() {
        val bizarre = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x12, 0x34, 0x56, 0x78)
        assertArrayEquals(bizarre, ImageStore.sansMetadonnees(bizarre))
    }

    @Test
    fun `le type conserve est reconnu a la signature`() {
        assertEquals("image/png", ImageStore.typeConserve(encoder(4, 4, Bitmap.CompressFormat.PNG)))
        assertEquals("image/jpeg", ImageStore.typeConserve(encoder(4, 4, Bitmap.CompressFormat.JPEG)))
        assertTrue(ImageStore.typeConserve("BM pas une image du tout".toByteArray()) == null)
    }
}
